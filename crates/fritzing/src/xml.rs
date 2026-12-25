//! A small, bounded XML tree. Sketches, part files, and drawings are all XML, and the reader
//! goes back and forth in them.

use board_model::ReadError;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Decoder, Reader, XmlVersion};

use crate::invalid;

/// Elements nested deeper than this are refused.
const MAX_DEPTH: usize = 64;
/// The most attributes that one element may have.
const MAX_ATTRIBUTES: usize = 256;
/// The most attributes in one file.
const MAX_ALL_ATTRIBUTES: usize = 8_000_000;
/// The most bytes of text kept for one element: labels and board texts are short.
const MAX_TEXT_BYTES: usize = 10_000;

#[derive(Debug, Default)]
pub(crate) struct Node {
    /// The element's name without a namespace prefix.
    pub name: String,
    attributes: Vec<(String, String)>,
    pub children: Vec<usize>,
    /// The element's own text, kept for `title`, `text`, `tspan`, and `style` only.
    pub text: String,
    /// Whether some of that text is left out, because it is too long.
    pub is_cut: bool,
}

impl Node {
    /// An attribute, by its name as written, with its prefix when it has one.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// A document. The first node is its root. It always has one.
#[derive(Debug)]
pub(crate) struct Tree {
    nodes: Vec<Node>,
    attributes: usize,
}

impl Tree {
    /// Reads UTF-8 XML with at most `most` elements. Entity declarations are refused.
    pub fn parse(bytes: &[u8], most: usize) -> Result<Self, ReadError> {
        let text = std::str::from_utf8(bytes).map_err(|_| invalid("the XML is not UTF-8"))?;
        let text = text.trim_start_matches('\u{feff}').trim_start();
        let mut reader = Reader::from_str(text);
        let mut tree = Self {
            nodes: Vec::new(),
            attributes: 0,
        };
        let mut open: Vec<usize> = Vec::new();
        loop {
            match reader.read_event().map_err(invalid)? {
                Event::Start(e) => {
                    if open.len() >= MAX_DEPTH {
                        return Err(invalid("the XML is nested too deep"));
                    }
                    let node = tree.add(&open, &e, reader.decoder(), most)?;
                    open.push(node);
                }
                Event::Empty(e) => {
                    tree.add(&open, &e, reader.decoder(), most)?;
                }
                Event::End(_) => {
                    open.pop();
                }
                Event::Text(e) => {
                    let text = e.xml_content(XmlVersion::Implicit1_0).map_err(invalid)?;
                    tree.add_text(&open, &text);
                }
                Event::CData(e) => {
                    let text = e.decode().map_err(invalid)?;
                    tree.add_text(&open, &text);
                }
                Event::GeneralRef(e) => {
                    let raw = format!("&{};", e.decode().map_err(invalid)?);
                    let text = quick_xml::escape::unescape(&raw).map_err(invalid)?;
                    tree.add_text(&open, &text);
                }
                Event::Decl(e) => {
                    if let Some(encoding) = e.encoding() {
                        if !encoding.map_err(invalid)?.eq_ignore_ascii_case(b"utf-8") {
                            return Err(invalid("the XML is not UTF-8"));
                        }
                    }
                }
                Event::DocType(e) => {
                    if e.as_ref().contains(&b'[') {
                        return Err(invalid("the XML declares entities of its own"));
                    }
                }
                Event::Eof => break,
                _ => {}
            }
        }
        if tree.nodes.is_empty() || !open.is_empty() {
            return Err(invalid("the XML is incomplete"));
        }
        Ok(tree)
    }

    fn add(
        &mut self,
        open: &[usize],
        e: &BytesStart<'_>,
        decoder: Decoder,
        most: usize,
    ) -> Result<usize, ReadError> {
        let id = self.nodes.len();
        if id >= most {
            return Err(invalid("the XML has too many elements"));
        }
        if open.is_empty() && id > 0 {
            return Err(invalid("the XML has more than one root"));
        }
        let mut node = Node {
            name: text_of(e.local_name().as_ref())?,
            ..Node::default()
        };
        for attribute in e.attributes() {
            let attribute = attribute.map_err(invalid)?;
            self.attributes = self.attributes.saturating_add(1);
            if node.attributes.len() >= MAX_ATTRIBUTES || self.attributes > MAX_ALL_ATTRIBUTES {
                return Err(invalid("the XML has too many attributes"));
            }
            let value = attribute
                .decoded_and_normalized_value(XmlVersion::Implicit1_0, decoder)
                .map_err(invalid)?;
            node.attributes
                .push((text_of(attribute.key.as_ref())?, value.into_owned()));
        }
        self.nodes.push(node);
        if let Some(parent) = open.last().and_then(|p| self.nodes.get_mut(*p)) {
            parent.children.push(id);
        }
        Ok(id)
    }

    fn add_text(&mut self, open: &[usize], text: &str) {
        let Some(node) = open.last().and_then(|n| self.nodes.get_mut(*n)) else {
            return;
        };
        let kept = matches!(node.name.as_str(), "title" | "text" | "tspan" | "style");
        if !kept {
            return;
        }
        if node.text.len().saturating_add(text.len()) <= MAX_TEXT_BYTES {
            node.text.push_str(text);
        } else {
            node.is_cut = true;
        }
    }

    pub fn root(&self) -> Option<&Node> {
        self.nodes.first()
    }

    /// How many elements the document has.
    pub fn count(&self) -> usize {
        self.nodes.len()
    }

    /// All the elements with this name, anywhere in the document.
    pub fn named<'t>(&'t self, name: &'t str) -> impl Iterator<Item = &'t Node> {
        self.nodes.iter().filter(move |node| node.name == name)
    }

    pub fn node(&self, id: usize) -> Option<&Node> {
        self.nodes.get(id)
    }

    /// The children of a node with this name.
    pub fn all<'t>(&'t self, node: &'t Node, name: &'t str) -> impl Iterator<Item = &'t Node> {
        node.children
            .iter()
            .filter_map(move |id| self.nodes.get(*id))
            .filter(move |child| child.name == name)
    }

    /// The first node on a path of names below a node.
    pub fn find<'t>(&'t self, node: &'t Node, path: &[&'t str]) -> Option<&'t Node> {
        let mut at = node;
        for name in path {
            at = self.all(at, name).next()?;
        }
        Some(at)
    }
}

fn text_of(bytes: &[u8]) -> Result<String, ReadError> {
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(invalid)
}

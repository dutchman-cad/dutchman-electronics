# Circuit JSON writer

We project neutral documents to deterministic Circuit JSON geometry arrays.
The public `encode` function validates first and returns bytes, a digest, and
loss notes. Strict mode refuses loss. We depend only on format crates.

See [the envelope and sources](../../../docs/neutral-format/tscircuit-writer.md).
The element definitions are vendored Circuit JSON, ISC licensed, at commit
`878683fc6c22e787b35c9257f05a0a62e7a43417`; their notice remains in
[third_party/circuit-json/LICENSE](../../../third_party/circuit-json/LICENSE).

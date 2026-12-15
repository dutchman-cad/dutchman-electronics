<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE eagle SYSTEM "eagle.dtd">
<eagle version="9.7.0">
<drawing>
<settings>
<setting alwaysvectorfont="no"/>
<setting verticaltext="up"/>
</settings>
<grid distance="2.54" unitdist="mm" unit="mm" style="lines" multiple="1" display="yes" altdistance="0.01" altunitdist="inch" altunit="inch"/>
<layers>
<layer number="1" name="Top" color="4" fill="1" visible="no" active="no"/>
<layer number="2" name="Route2" color="16" fill="1" visible="no" active="no"/>
<layer number="15" name="Route15" color="23" fill="1" visible="no" active="no"/>
<layer number="16" name="Bottom" color="1" fill="1" visible="no" active="no"/>
<layer number="17" name="Pads" color="2" fill="1" visible="no" active="no"/>
<layer number="18" name="Vias" color="2" fill="1" visible="no" active="no"/>
<layer number="19" name="Unrouted" color="6" fill="1" visible="no" active="no"/>
<layer number="20" name="Dimension" color="24" fill="1" visible="no" active="no"/>
<layer number="21" name="tPlace" color="7" fill="1" visible="no" active="no"/>
<layer number="22" name="bPlace" color="7" fill="1" visible="no" active="no"/>
<layer number="23" name="tOrigins" color="15" fill="1" visible="no" active="no"/>
<layer number="24" name="bOrigins" color="15" fill="1" visible="no" active="no"/>
<layer number="25" name="tNames" color="7" fill="1" visible="no" active="no"/>
<layer number="26" name="bNames" color="7" fill="1" visible="no" active="no"/>
<layer number="27" name="tValues" color="7" fill="1" visible="no" active="no"/>
<layer number="28" name="bValues" color="7" fill="1" visible="no" active="no"/>
<layer number="29" name="tStop" color="7" fill="3" visible="no" active="no"/>
<layer number="30" name="bStop" color="7" fill="6" visible="no" active="no"/>
<layer number="31" name="tCream" color="7" fill="4" visible="no" active="no"/>
<layer number="32" name="bCream" color="7" fill="5" visible="no" active="no"/>
<layer number="33" name="tFinish" color="6" fill="3" visible="no" active="no"/>
<layer number="34" name="bFinish" color="6" fill="6" visible="no" active="no"/>
<layer number="35" name="tGlue" color="7" fill="4" visible="no" active="no"/>
<layer number="36" name="bGlue" color="7" fill="5" visible="no" active="no"/>
<layer number="37" name="tTest" color="7" fill="1" visible="no" active="no"/>
<layer number="38" name="bTest" color="7" fill="1" visible="no" active="no"/>
<layer number="39" name="tKeepout" color="4" fill="11" visible="no" active="no"/>
<layer number="40" name="bKeepout" color="1" fill="11" visible="no" active="no"/>
<layer number="41" name="tRestrict" color="4" fill="10" visible="no" active="no"/>
<layer number="42" name="bRestrict" color="1" fill="10" visible="no" active="no"/>
<layer number="43" name="vRestrict" color="2" fill="10" visible="no" active="no"/>
<layer number="44" name="Drills" color="7" fill="1" visible="no" active="no"/>
<layer number="45" name="Holes" color="7" fill="1" visible="no" active="no"/>
<layer number="46" name="Milling" color="3" fill="1" visible="no" active="no"/>
<layer number="47" name="Measures" color="7" fill="1" visible="no" active="no"/>
<layer number="48" name="Document" color="7" fill="1" visible="no" active="no"/>
<layer number="49" name="Reference" color="7" fill="1" visible="no" active="no"/>
<layer number="51" name="tDocu" color="7" fill="1" visible="no" active="no"/>
<layer number="52" name="bDocu" color="7" fill="1" visible="no" active="no"/>
<layer number="88" name="SimResults" color="9" fill="1" visible="yes" active="yes"/>
<layer number="89" name="SimProbes" color="9" fill="1" visible="yes" active="yes"/>
<layer number="90" name="Modules" color="5" fill="1" visible="yes" active="yes"/>
<layer number="91" name="Nets" color="2" fill="1" visible="yes" active="yes"/>
<layer number="92" name="Busses" color="1" fill="1" visible="yes" active="yes"/>
<layer number="93" name="Pins" color="2" fill="1" visible="no" active="yes"/>
<layer number="94" name="Symbols" color="4" fill="1" visible="yes" active="yes"/>
<layer number="95" name="Names" color="7" fill="1" visible="yes" active="yes"/>
<layer number="96" name="Values" color="7" fill="1" visible="yes" active="yes"/>
<layer number="97" name="Info" color="7" fill="1" visible="yes" active="yes"/>
<layer number="98" name="Guide" color="6" fill="1" visible="yes" active="yes"/>
<layer number="255" name="Undefined" color="7" fill="1" visible="yes" active="yes"/>
</layers>
<schematic xreflabel="%F%N/%S.%C%R" xrefpart="/%S.%C%R">
<libraries>
<library name="fixtures">
<packages>
<package name="R0603">
<smd name="1" x="-0.02095625" y="0" dx="0.02031875" dy="0.02413125" layer="1"/>
<smd name="2" x="0.02095625" y="0" dx="0.02031875" dy="0.02413125" layer="1"/>
<wire x1="-0.040640625" y1="-0.02031875" x2="0.040640625" y2="-0.02031875" width="0.003046875" layer="21"/>
<wire x1="0.040640625" y1="-0.02031875" x2="0.040640625" y2="0.02031875" width="0.003046875" layer="21"/>
<wire x1="0.040640625" y1="0.02031875" x2="-0.040640625" y2="0.02031875" width="0.003046875" layer="21"/>
<wire x1="-0.040640625" y1="0.02031875" x2="-0.040640625" y2="-0.02031875" width="0.003046875" layer="21"/>
<text x="-0.040640625" y="0.03301875" size="1.27" layer="25">&gt;NAME</text>
<text x="-0.040640625" y="-0.05841875" size="1.27" layer="27">&gt;VALUE</text>
</package>
<package name="TH2">
<pad name="1" x="0" y="0" drill="0.022859375" diameter="0.040640625"/>
<pad name="2" x="0.12903125" y="0" drill="0.022859375" diameter="0.060959375" shape="long"/>
<wire x1="-0.0381" y1="-0.0381" x2="0.16713125" y2="-0.0381" width="0.003046875" layer="21"/>
<wire x1="0.16713125" y1="-0.0381" x2="0.16713125" y2="0.0381" width="0.003046875" layer="21"/>
<wire x1="0.16713125" y1="0.0381" x2="-0.0381" y2="0.0381" width="0.003046875" layer="21"/>
<wire x1="-0.0381" y1="0.0381" x2="-0.0381" y2="-0.0381" width="0.003046875" layer="21"/>
<text x="-0.0381" y="0.0508" size="1.27" layer="25">&gt;NAME</text>
<text x="-0.0381" y="-0.0762" size="1.27" layer="27">&gt;VALUE</text>
</package>
<package name="FIXT3">
<smd name="1" x="-0.02413125" y="-0.0254" dx="0.015240625" dy="0.0254" layer="1"/>
<smd name="2" x="0.02413125" y="-0.0254" dx="0.015240625" dy="0.0254" layer="1"/>
<smd name="3" x="0" y="0.0254" dx="0.015240625" dy="0.0254" layer="1"/>
<wire x1="-0.03683125" y1="-0.016509375" x2="0.03683125" y2="-0.016509375" width="0.003046875" layer="21"/>
<wire x1="0.03683125" y1="-0.016509375" x2="0.03683125" y2="0.016509375" width="0.003046875" layer="21"/>
<wire x1="0.03683125" y1="0.016509375" x2="-0.03683125" y2="0.016509375" width="0.003046875" layer="21"/>
<wire x1="-0.03683125" y1="0.016509375" x2="-0.03683125" y2="-0.016509375" width="0.003046875" layer="21"/>
<text x="-0.03683125" y="0.029209375" size="1.27" layer="25">&gt;NAME</text>
<text x="-0.03683125" y="-0.054609375" size="1.27" layer="27">&gt;VALUE</text>
</package>
</packages>
<symbols>
<symbol name="R">
<wire x1="-64.516" y1="32.258" x2="64.516" y2="32.258" width="6.4516" layer="94"/>
<wire x1="64.516" y1="32.258" x2="64.516" y2="-32.258" width="6.4516" layer="94"/>
<wire x1="64.516" y1="-32.258" x2="-64.516" y2="-32.258" width="6.4516" layer="94"/>
<wire x1="-64.516" y1="-32.258" x2="-64.516" y2="32.258" width="6.4516" layer="94"/>
<pin name="1" x="-193.548" y="32.258" length="short" direction="pas"/>
<pin name="2" x="-193.548" y="-32.258" length="short" direction="pas"/>
<text x="-64.516" y="64.516" size="1.778" layer="95">&gt;NAME</text>
<text x="-64.516" y="-96.774" size="1.778" layer="96">&gt;VALUE</text>
</symbol>
<symbol name="CONN2">
<wire x1="-64.516" y1="32.258" x2="64.516" y2="32.258" width="6.4516" layer="94"/>
<wire x1="64.516" y1="32.258" x2="64.516" y2="-32.258" width="6.4516" layer="94"/>
<wire x1="64.516" y1="-32.258" x2="-64.516" y2="-32.258" width="6.4516" layer="94"/>
<wire x1="-64.516" y1="-32.258" x2="-64.516" y2="32.258" width="6.4516" layer="94"/>
<pin name="1" x="-193.548" y="32.258" length="short" direction="pas"/>
<pin name="2" x="-193.548" y="-32.258" length="short" direction="pas"/>
<text x="-64.516" y="64.516" size="1.778" layer="95">&gt;NAME</text>
<text x="-64.516" y="-96.774" size="1.778" layer="96">&gt;VALUE</text>
</symbol>
<symbol name="FIXT3">
<wire x1="-64.516" y1="64.516" x2="64.516" y2="64.516" width="6.4516" layer="94"/>
<wire x1="64.516" y1="64.516" x2="64.516" y2="-64.516" width="6.4516" layer="94"/>
<wire x1="64.516" y1="-64.516" x2="-64.516" y2="-64.516" width="6.4516" layer="94"/>
<wire x1="-64.516" y1="-64.516" x2="-64.516" y2="64.516" width="6.4516" layer="94"/>
<pin name="1" x="-193.548" y="64.516" length="short" direction="pas"/>
<pin name="2" x="-193.548" y="0" length="short" direction="pas"/>
<pin name="3" x="-193.548" y="-64.516" length="short" direction="pas"/>
<text x="-64.516" y="96.774" size="1.778" layer="95">&gt;NAME</text>
<text x="-64.516" y="-129.032" size="1.778" layer="96">&gt;VALUE</text>
</symbol>
</symbols>
<devicesets>
<deviceset name="R0603" prefix="R" uservalue="yes">
<gates>
<gate name="G$1" symbol="R" x="0" y="0"/>
</gates>
<devices>
<device name="" package="R0603">
<connects>
<connect gate="G$1" pin="1" pad="1"/>
<connect gate="G$1" pin="2" pad="2"/>
</connects>
<technologies>
<technology name="">
<attribute name="CATEGORY_L1" value="" constant="no"/>
<attribute name="CATEGORY_L2" value="" constant="no"/>
<attribute name="DATASHEET" value="" constant="no"/>
<attribute name="MANUFACTURER" value="" constant="no"/>
<attribute name="MPN" value="" constant="no"/>
<attribute name="VALUE" value="" constant="no"/>
<attribute name="VENDOR" value="" constant="no"/>
<attribute name="VPN" value="" constant="no"/>
<attribute name="PACKAGE" value="" constant="no"/>
</technology>
</technologies>
</device>
</devices>
</deviceset>
<deviceset name="TH2" prefix="J" uservalue="yes">
<gates>
<gate name="G$1" symbol="CONN2" x="0" y="0"/>
</gates>
<devices>
<device name="" package="TH2">
<connects>
<connect gate="G$1" pin="1" pad="1"/>
<connect gate="G$1" pin="2" pad="2"/>
</connects>
<technologies>
<technology name="">
<attribute name="CATEGORY_L1" value="" constant="no"/>
<attribute name="CATEGORY_L2" value="" constant="no"/>
<attribute name="DATASHEET" value="" constant="no"/>
<attribute name="MANUFACTURER" value="" constant="no"/>
<attribute name="MPN" value="" constant="no"/>
<attribute name="VALUE" value="" constant="no"/>
<attribute name="VENDOR" value="" constant="no"/>
<attribute name="VPN" value="" constant="no"/>
<attribute name="PACKAGE" value="" constant="no"/>
</technology>
</technologies>
</device>
</devices>
</deviceset>
<deviceset name="FIXT3" prefix="U" uservalue="yes">
<gates>
<gate name="G$1" symbol="FIXT3" x="0" y="0"/>
</gates>
<devices>
<device name="" package="FIXT3">
<connects>
<connect gate="G$1" pin="1" pad="1"/>
<connect gate="G$1" pin="2" pad="2"/>
<connect gate="G$1" pin="3" pad="3"/>
</connects>
<technologies>
<technology name="">
<attribute name="CATEGORY_L1" value="" constant="no"/>
<attribute name="CATEGORY_L2" value="" constant="no"/>
<attribute name="DATASHEET" value="" constant="no"/>
<attribute name="MANUFACTURER" value="" constant="no"/>
<attribute name="MPN" value="" constant="no"/>
<attribute name="VALUE" value="" constant="no"/>
<attribute name="VENDOR" value="" constant="no"/>
<attribute name="VPN" value="" constant="no"/>
<attribute name="PACKAGE" value="" constant="no"/>
</technology>
</technologies>
</device>
</devices>
</deviceset>
</devicesets>
</library>
</libraries>
<attributes>
</attributes>
<variantdefs>
</variantdefs>
<classes>
<class number="0" name="default" width="0" drill="0">
</class>
</classes>
<parts>
<part name="R1" library="fixtures" deviceset="R0603" device="" value="10k"/>
<part name="R2" library="fixtures" deviceset="R0603" device="" value="1k"/>
<part name="R3" library="fixtures" deviceset="R0603" device="" value="2k2"/>
<part name="J1" library="fixtures" deviceset="TH2" device="" value="HDR2"/>
<part name="R4" library="fixtures" deviceset="R0603" device="" value="4k7"/>
<part name="R5" library="fixtures" deviceset="R0603" device="" value="100k"/>
<part name="U1" library="fixtures" deviceset="FIXT3" device="" value="FIXT3"/>
</parts>
<sheets>
<sheet>
<plain>
</plain>
<instances>
<instance part="R1" gate="G$1" x="20" y="20" smashed="yes">
<attribute name="NAME" x="-44.516" y="84.516" size="1.778" layer="95"/>
<attribute name="VALUE" x="-44.516" y="-76.774" size="1.778" layer="96"/>
</instance>
<instance part="R2" gate="G$1" x="40" y="20" smashed="yes">
<attribute name="NAME" x="-24.516" y="84.516" size="1.778" layer="95"/>
<attribute name="VALUE" x="-24.516" y="-76.774" size="1.778" layer="96"/>
</instance>
<instance part="R3" gate="G$1" x="60" y="20" smashed="yes">
<attribute name="NAME" x="-4.516" y="84.516" size="1.778" layer="95"/>
<attribute name="VALUE" x="-4.516" y="-76.774" size="1.778" layer="96"/>
</instance>
<instance part="J1" gate="G$1" x="80" y="20" smashed="yes">
<attribute name="NAME" x="15.484" y="84.516" size="1.778" layer="95"/>
<attribute name="VALUE" x="15.484" y="-76.774" size="1.778" layer="96"/>
</instance>
</instances>
<busses>
<bus name="D[0..1]">
<segment>
<wire x1="10" y1="60" x2="60" y2="60" width="0.762" layer="92"/>
</segment>
</bus>
</busses>
<nets>
<net name="D0" class="0">
<segment>
<wire x1="20" y1="60" x2="20" y2="50" width="0.1524" layer="91"/>
</segment>
</net>
<net name="D1" class="0">
<segment>
<wire x1="40" y1="60" x2="40" y2="50" width="0.1524" layer="91"/>
</segment>
</net>
</nets>
</sheet>
<sheet>
<plain>
</plain>
<instances>
<instance part="R4" gate="G$1" x="20" y="20" smashed="yes">
<attribute name="NAME" x="-44.516" y="84.516" size="1.778" layer="95"/>
<attribute name="VALUE" x="-44.516" y="-76.774" size="1.778" layer="96"/>
</instance>
<instance part="R5" gate="G$1" x="40" y="20" smashed="yes">
<attribute name="NAME" x="-24.516" y="84.516" size="1.778" layer="95"/>
<attribute name="VALUE" x="-24.516" y="-76.774" size="1.778" layer="96"/>
</instance>
<instance part="U1" gate="G$1" x="60" y="20" smashed="yes">
<attribute name="NAME" x="-4.516" y="116.774" size="1.778" layer="95"/>
<attribute name="VALUE" x="-4.516" y="-109.032" size="1.778" layer="96"/>
</instance>
</instances>
<busses>
</busses>
<nets>
</nets>
</sheet>
</sheets>
</schematic>
</drawing>
</eagle>

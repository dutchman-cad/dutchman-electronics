<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE eagle SYSTEM "eagle.dtd">
<eagle version="9.7.0">
<drawing>
<schematic>
<libraries>
<library name="parts">
<symbols>
<symbol name="LED">
<pin name="A" x="0" y="0.0" length="short" direction="pas"/>
<pin name="C" x="0" y="2.54" length="short" direction="pas"/>
</symbol>
<symbol name="R">
<pin name="1" x="0" y="0.0" length="short" direction="pas"/>
<pin name="2" x="0" y="2.54" length="short" direction="pas"/>
</symbol>
<symbol name="NPN">
<pin name="B" x="0" y="0.0" length="short" direction="pas"/>
<pin name="E" x="0" y="2.54" length="short" direction="pas"/>
<pin name="C" x="0" y="5.08" length="short" direction="pas"/>
</symbol>
<symbol name="CONN4">
<pin name="1" x="0" y="0.0" length="short" direction="pas"/>
<pin name="2" x="0" y="2.54" length="short" direction="pas"/>
<pin name="3" x="0" y="5.08" length="short" direction="pas"/>
<pin name="4" x="0" y="7.62" length="short" direction="pas"/>
</symbol>
</symbols>
<devicesets>
<deviceset name="LED">
<gates>
<gate name="G$1" symbol="LED" x="0" y="0"/>
</gates>
<devices>
<device name="" package="LED0603">
<connects>
<connect gate="G$1" pin="A" pad="2"/>
<connect gate="G$1" pin="C" pad="1"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="LED-GREEN">
<gates>
<gate name="G$1" symbol="LED" x="0" y="0"/>
</gates>
<devices>
<device name="" package="LED0603">
<connects>
<connect gate="G$1" pin="A" pad="2"/>
<connect gate="G$1" pin="C" pad="1"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="RES">
<gates>
<gate name="G$1" symbol="R" x="0" y="0"/>
</gates>
<devices>
<device name="" package="R0603">
<connects>
<connect gate="G$1" pin="1" pad="1"/>
<connect gate="G$1" pin="2" pad="2"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="NPN">
<gates>
<gate name="G$1" symbol="NPN" x="0" y="0"/>
</gates>
<devices>
<device name="" package="SOT23">
<connects>
<connect gate="G$1" pin="B" pad="1"/>
<connect gate="G$1" pin="E" pad="2"/>
<connect gate="G$1" pin="C" pad="3"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="CONN">
<gates>
<gate name="G$1" symbol="CONN4" x="0" y="0"/>
</gates>
<devices>
<device name="" package="CONN4">
<connects>
<connect gate="G$1" pin="1" pad="1"/>
<connect gate="G$1" pin="2" pad="2"/>
<connect gate="G$1" pin="3" pad="3"/>
<connect gate="G$1" pin="4" pad="4"/>
</connects>
</device>
</devices>
</deviceset>
</devicesets>
</library>
</libraries>
<parts>
<part name="D1" library="parts" deviceset="LED" device="" value="RED"/>
<part name="D2" library="parts" deviceset="LED-GREEN" device="" value=""/>
<part name="R1" library="parts" deviceset="RES" device="" value="330"/>
<part name="R2" library="parts" deviceset="RES" device="" value="1k"/>
<part name="Q1" library="parts" deviceset="NPN" device="" value="NPN"/>
<part name="J1" library="parts" deviceset="CONN" device="" value=""/>
</parts>
<sheets>
<sheet>
</sheet>
</sheets>
</schematic>
</drawing>
</eagle>

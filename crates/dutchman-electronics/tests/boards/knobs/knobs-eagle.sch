<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE eagle SYSTEM "eagle.dtd">
<eagle version="9.7.0">
<drawing>
<schematic>
<libraries>
<library name="parts">
<symbols>
<symbol name="SWITCHES">
<pin name="P1" x="0" y="0.0" length="short" direction="pas"/>
<pin name="P2" x="0" y="2.54" length="short" direction="pas"/>
<pin name="P3" x="0" y="5.08" length="short" direction="pas"/>
<pin name="P4" x="0" y="7.62" length="short" direction="pas"/>
<pin name="P5" x="0" y="10.16" length="short" direction="pas"/>
<pin name="P6" x="0" y="12.7" length="short" direction="pas"/>
<pin name="P7" x="0" y="15.24" length="short" direction="pas"/>
<pin name="P8" x="0" y="17.78" length="short" direction="pas"/>
</symbol>
<symbol name="RELAY">
<pin name="COIL1" x="0" y="0.0" length="short" direction="pas"/>
<pin name="COIL2" x="0" y="2.54" length="short" direction="pas"/>
<pin name="COM1" x="0" y="5.08" length="short" direction="pas"/>
<pin name="NO1" x="0" y="7.62" length="short" direction="pas"/>
<pin name="NC1" x="0" y="10.16" length="short" direction="pas"/>
<pin name="COM2" x="0" y="12.7" length="short" direction="pas"/>
<pin name="NO2" x="0" y="15.24" length="short" direction="pas"/>
<pin name="NC2" x="0" y="17.78" length="short" direction="pas"/>
</symbol>
</symbols>
<devicesets>
<deviceset name="DIP-SWITCH">
<gates>
<gate name="G$1" symbol="SWITCHES" x="0" y="0"/>
</gates>
<devices>
<device name="" package="EIGHT">
<connects>
<connect gate="G$1" pin="P1" pad="1"/>
<connect gate="G$1" pin="P2" pad="2"/>
<connect gate="G$1" pin="P3" pad="3"/>
<connect gate="G$1" pin="P4" pad="4"/>
<connect gate="G$1" pin="P5" pad="5"/>
<connect gate="G$1" pin="P6" pad="6"/>
<connect gate="G$1" pin="P7" pad="7"/>
<connect gate="G$1" pin="P8" pad="8"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="TWO-POLES">
<gates>
<gate name="G$1" symbol="RELAY" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK">
<connects>
<connect gate="G$1" pin="COIL1" pad="1"/>
<connect gate="G$1" pin="COIL2" pad="2"/>
<connect gate="G$1" pin="COM1" pad="3"/>
<connect gate="G$1" pin="NO1" pad="4"/>
<connect gate="G$1" pin="NC1" pad="5"/>
<connect gate="G$1" pin="COM2" pad="6"/>
<connect gate="G$1" pin="NO2" pad="7"/>
<connect gate="G$1" pin="NC2" pad="8"/>
</connects>
</device>
</devices>
</deviceset>
</devicesets>
</library>
</libraries>
<parts>
<part name="S1" library="parts" deviceset="DIP-SWITCH" device="" value="ADDRESS"/>
<part name="K1" library="parts" deviceset="TWO-POLES" device="" value="TWO"/>
</parts>
<sheets>
<sheet>
</sheet>
</sheets>
</schematic>
</drawing>
</eagle>

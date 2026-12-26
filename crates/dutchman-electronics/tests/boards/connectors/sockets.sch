<?xml version="1.0" encoding="utf-8"?>
<eagle version="9.7.0">
<drawing>
<schematic>
<libraries>
<library name="parts">
<symbols>
<symbol name="CONN2">
<pin name="TX" x="0" y="0" length="short" direction="pas"/>
<pin name="RX" x="0" y="2.54" length="short" direction="pas"/>
</symbol>
</symbols>
<devicesets>
<deviceset name="PAIR">
<gates>
<gate name="G$1" symbol="CONN2" x="0" y="0"/>
</gates>
<devices>
<device name="" package="PAIR">
<connects>
<connect gate="G$1" pin="TX" pad="2"/>
<connect gate="G$1" pin="RX" pad="1"/>
</connects>
</device>
</devices>
</deviceset>
</devicesets>
</library>
</libraries>
<parts>
<part name="P2" library="parts" deviceset="PAIR" device="" value=""/>
</parts>
<sheets><sheet/></sheets>
</schematic>
</drawing>
</eagle>

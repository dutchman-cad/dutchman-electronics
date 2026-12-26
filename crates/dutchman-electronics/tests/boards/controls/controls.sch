<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE eagle SYSTEM "eagle.dtd">
<eagle version="9.7.0">
<drawing><schematic><libraries><library name="parts">
<symbols><symbol name="PushButton">
<pin name="NO" x="0" y="0" length="short" direction="pas"/>
<pin name="COM" x="0" y="2.54" length="short" direction="pas"/>
</symbol></symbols>
<devicesets><deviceset name="PushButton">
<gates><gate name="G$1" symbol="PushButton" x="0" y="0"/></gates>
<devices><device name="" package="PAIR"><connects>
<connect gate="G$1" pin="NO" pad="1"/>
<connect gate="G$1" pin="COM" pad="2"/>
</connects></device></devices>
</deviceset></devicesets></library></libraries>
<parts><part name="SW1" library="parts" deviceset="PushButton" device="" value="START"/></parts>
<sheets><sheet></sheet></sheets></schematic></drawing></eagle>

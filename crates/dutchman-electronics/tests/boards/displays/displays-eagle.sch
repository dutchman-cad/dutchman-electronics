<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE eagle SYSTEM "eagle.dtd">
<eagle version="9.7.0">
<drawing>
<schematic>
<libraries>
<library name="parts">
<symbols>
<symbol name="Part_DS1">
<pin name="GND" x="0" y="0.0" length="short" direction="pas"/>
<pin name="VCC" x="0" y="2.54" length="short" direction="pas"/>
<pin name="SCL" x="0" y="5.08" length="short" direction="pas"/>
<pin name="SDA" x="0" y="7.62" length="short" direction="pas"/>
</symbol>
<symbol name="Part_DS2">
<pin name="RS" x="0" y="0.0" length="short" direction="pas"/>
<pin name="E" x="0" y="2.54" length="short" direction="pas"/>
<pin name="D0" x="0" y="5.08" length="short" direction="pas"/>
<pin name="D1" x="0" y="7.62" length="short" direction="pas"/>
</symbol>
<symbol name="Part_DS3">
<pin name="SCK" x="0" y="0.0" length="short" direction="pas"/>
<pin name="MOSI" x="0" y="2.54" length="short" direction="pas"/>
<pin name="CS" x="0" y="5.08" length="short" direction="pas"/>
<pin name="RST" x="0" y="7.62" length="short" direction="pas"/>
<pin name="DC" x="0" y="10.16" length="short" direction="pas"/>
<pin name="LED+" x="0" y="12.7" length="short" direction="pas"/>
<pin name="LED-" x="0" y="15.24" length="short" direction="pas"/>
<pin name="T_SCL" x="0" y="17.78" length="short" direction="pas"/>
<pin name="T_SDA" x="0" y="20.32" length="short" direction="pas"/>
</symbol>
<symbol name="Graphic_epaper_display">
<pin name="1" x="0" y="0.0" length="short" direction="pas"/>
<pin name="2" x="0" y="2.54" length="short" direction="pas"/>
</symbol>
<symbol name="Part_DS5">
<pin name="1" x="0" y="0.0" length="short" direction="pas"/>
<pin name="2" x="0" y="2.54" length="short" direction="pas"/>
</symbol>
<symbol name="Part_M1">
<pin name="A+" x="0" y="0.0" length="short" direction="pas"/>
<pin name="A-" x="0" y="2.54" length="short" direction="pas"/>
<pin name="B+" x="0" y="5.08" length="short" direction="pas"/>
<pin name="B-" x="0" y="7.62" length="short" direction="pas"/>
</symbol>
<symbol name="Part_M2">
<pin name="+" x="0" y="0.0" length="short" direction="pas"/>
<pin name="-" x="0" y="2.54" length="short" direction="pas"/>
</symbol>
<symbol name="Part_M3">
<pin name="PWM" x="0" y="0.0" length="short" direction="pas"/>
<pin name="VCC" x="0" y="2.54" length="short" direction="pas"/>
<pin name="GND" x="0" y="5.08" length="short" direction="pas"/>
</symbol>
<symbol name="Part_HAP1">
<pin name="+" x="0" y="0.0" length="short" direction="pas"/>
<pin name="-" x="0" y="2.54" length="short" direction="pas"/>
</symbol>
<symbol name="Part_HAP2">
<pin name="+" x="0" y="0.0" length="short" direction="pas"/>
<pin name="-" x="0" y="2.54" length="short" direction="pas"/>
</symbol>
<symbol name="Part_HAP3">
<pin name="1" x="0" y="0.0" length="short" direction="pas"/>
<pin name="2" x="0" y="2.54" length="short" direction="pas"/>
</symbol>
<symbol name="Part_Q1">
<pin name="B" x="0" y="0.0" length="short" direction="pas"/>
<pin name="E" x="0" y="2.54" length="short" direction="pas"/>
<pin name="C" x="0" y="5.08" length="short" direction="pas"/>
</symbol>
<symbol name="Part_R1">
<pin name="1" x="0" y="0.0" length="short" direction="pas"/>
<pin name="2" x="0" y="2.54" length="short" direction="pas"/>
</symbol>
<symbol name="Part_D1">
<pin name="K" x="0" y="0.0" length="short" direction="pas"/>
<pin name="A" x="0" y="2.54" length="short" direction="pas"/>
</symbol>
<symbol name="Part_J1">
<pin name="1" x="0" y="0.0" length="short" direction="pas"/>
<pin name="2" x="0" y="2.54" length="short" direction="pas"/>
</symbol>
<symbol name="Part_U2">
<pin name="1" x="0" y="0.0" length="short" direction="pas"/>
<pin name="2" x="0" y="2.54" length="short" direction="pas"/>
</symbol>
<symbol name="Part_U3">
<pin name="1" x="0" y="0.0" length="short" direction="pas"/>
<pin name="2" x="0" y="2.54" length="short" direction="pas"/>
</symbol>
<symbol name="Part_ZZ1">
<pin name="1" x="0" y="0.0" length="short" direction="pas"/>
<pin name="2" x="0" y="2.54" length="short" direction="pas"/>
</symbol>
<symbol name="Part_U1">
<pin name="1" x="0" y="0.0" length="short" direction="pas"/>
<pin name="2" x="0" y="2.54" length="short" direction="pas"/>
<pin name="3" x="0" y="5.08" length="short" direction="pas"/>
<pin name="4" x="0" y="7.62" length="short" direction="pas"/>
</symbol>
</symbols>
<devicesets>
<deviceset name="DS1">
<gates>
<gate name="G$1" symbol="Part_DS1" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-DS1">
<connects>
<connect gate="G$1" pin="GND" pad="1"/>
<connect gate="G$1" pin="VCC" pad="2"/>
<connect gate="G$1" pin="SCL" pad="3"/>
<connect gate="G$1" pin="SDA" pad="4"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="DS2">
<gates>
<gate name="G$1" symbol="Part_DS2" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-DS2">
<connects>
<connect gate="G$1" pin="RS" pad="1"/>
<connect gate="G$1" pin="E" pad="2"/>
<connect gate="G$1" pin="D0" pad="3"/>
<connect gate="G$1" pin="D1" pad="4"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="DS3">
<gates>
<gate name="G$1" symbol="Part_DS3" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-DS3">
<connects>
<connect gate="G$1" pin="SCK" pad="1"/>
<connect gate="G$1" pin="MOSI" pad="2"/>
<connect gate="G$1" pin="CS" pad="3"/>
<connect gate="G$1" pin="RST" pad="4"/>
<connect gate="G$1" pin="DC" pad="5"/>
<connect gate="G$1" pin="LED+" pad="6"/>
<connect gate="G$1" pin="LED-" pad="7"/>
<connect gate="G$1" pin="T_SCL" pad="8"/>
<connect gate="G$1" pin="T_SDA" pad="9"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="DS4">
<gates>
<gate name="G$1" symbol="Graphic_epaper_display" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-DS4">
<connects>
<connect gate="G$1" pin="1" pad="1"/>
<connect gate="G$1" pin="2" pad="2"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="DS5">
<gates>
<gate name="G$1" symbol="Part_DS5" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-DS5">
<connects>
<connect gate="G$1" pin="1" pad="1"/>
<connect gate="G$1" pin="2" pad="2"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="M1">
<gates>
<gate name="G$1" symbol="Part_M1" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-M1">
<connects>
<connect gate="G$1" pin="A+" pad="1"/>
<connect gate="G$1" pin="A-" pad="2"/>
<connect gate="G$1" pin="B+" pad="3"/>
<connect gate="G$1" pin="B-" pad="4"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="M2">
<gates>
<gate name="G$1" symbol="Part_M2" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-M2">
<connects>
<connect gate="G$1" pin="+" pad="1"/>
<connect gate="G$1" pin="-" pad="2"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="M3">
<gates>
<gate name="G$1" symbol="Part_M3" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-M3">
<connects>
<connect gate="G$1" pin="PWM" pad="1"/>
<connect gate="G$1" pin="VCC" pad="2"/>
<connect gate="G$1" pin="GND" pad="3"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="HAP1">
<gates>
<gate name="G$1" symbol="Part_HAP1" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-HAP1">
<connects>
<connect gate="G$1" pin="+" pad="1"/>
<connect gate="G$1" pin="-" pad="2"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="HAP2">
<gates>
<gate name="G$1" symbol="Part_HAP2" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-HAP2">
<connects>
<connect gate="G$1" pin="+" pad="1"/>
<connect gate="G$1" pin="-" pad="2"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="HAP3">
<gates>
<gate name="G$1" symbol="Part_HAP3" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-HAP3">
<connects>
<connect gate="G$1" pin="1" pad="1"/>
<connect gate="G$1" pin="2" pad="2"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="Q1">
<gates>
<gate name="G$1" symbol="Part_Q1" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-Q1">
<connects>
<connect gate="G$1" pin="B" pad="1"/>
<connect gate="G$1" pin="E" pad="2"/>
<connect gate="G$1" pin="C" pad="3"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="R1">
<gates>
<gate name="G$1" symbol="Part_R1" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-R1">
<connects>
<connect gate="G$1" pin="1" pad="1"/>
<connect gate="G$1" pin="2" pad="2"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="D1">
<gates>
<gate name="G$1" symbol="Part_D1" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-D1">
<connects>
<connect gate="G$1" pin="K" pad="1"/>
<connect gate="G$1" pin="A" pad="2"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="J1">
<gates>
<gate name="G$1" symbol="Part_J1" x="0" y="0"/>
</gates>
<devices>
<device name="" package="HEADER-J1">
<connects>
<connect gate="G$1" pin="1" pad="1"/>
<connect gate="G$1" pin="2" pad="2"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="U2">
<gates>
<gate name="G$1" symbol="Part_U2" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-U2">
<connects>
<connect gate="G$1" pin="1" pad="1"/>
<connect gate="G$1" pin="2" pad="2"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="U3">
<gates>
<gate name="G$1" symbol="Part_U3" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-U3">
<connects>
<connect gate="G$1" pin="1" pad="1"/>
<connect gate="G$1" pin="2" pad="2"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="ZZ1">
<gates>
<gate name="G$1" symbol="Part_ZZ1" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-ZZ1">
<connects>
<connect gate="G$1" pin="1" pad="1"/>
<connect gate="G$1" pin="2" pad="2"/>
</connects>
</device>
</devices>
</deviceset>
<deviceset name="U1">
<gates>
<gate name="G$1" symbol="Part_U1" x="0" y="0"/>
</gates>
<devices>
<device name="" package="BLOCK-U1">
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
<part name="DS1" library="parts" deviceset="DS1" device="" value="OLED 128x64 SSD1306 I2C"/>
<part name="DS2" library="parts" deviceset="DS2" device="" value="Character LCD 20x4 parallel"/>
<part name="DS3" library="parts" deviceset="DS3" device="" value="TFT graphic display 240x320 SPI capacitive touch"/>
<part name="DS4" library="parts" deviceset="DS4" device="" value="Graphic epaper display 200x100"/>
<part name="DS5" library="parts" deviceset="DS5" device="" value="Segment display 4 digits"/>
<part name="M1" library="parts" deviceset="M1" device="" value="Stepper motor"/>
<part name="M2" library="parts" deviceset="M2" device="" value="DC motor"/>
<part name="M3" library="parts" deviceset="M3" device="" value="Servo motor"/>
<part name="HAP1" library="parts" deviceset="HAP1" device="" value="ERM vibration motor"/>
<part name="HAP2" library="parts" deviceset="HAP2" device="" value="LRA haptic"/>
<part name="HAP3" library="parts" deviceset="HAP3" device="" value="Vibrator"/>
<part name="Q1" library="parts" deviceset="Q1" device="" value="NPN"/>
<part name="R1" library="parts" deviceset="R1" device="" value="1k"/>
<part name="D1" library="parts" deviceset="D1" device="" value="1N4148"/>
<part name="J1" library="parts" deviceset="J1" device="" value="Display motor connector"/>
<part name="U2" library="parts" deviceset="U2" device="" value="Display controller SSD1306"/>
<part name="U3" library="parts" deviceset="U3" device="" value="Stepper motor driver"/>
<part name="ZZ1" library="parts" deviceset="ZZ1" device="" value="Undisplayed motorized 128x64 20x4"/>
<part name="U1" library="parts" deviceset="U1" device="" value="MCU"/>
</parts>
<sheets>
<sheet>
</sheet>
</sheets>
</schematic>
</drawing>
</eagle>

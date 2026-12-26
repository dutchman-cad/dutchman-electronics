# Boards measured for the Eagle reader

Some rules of the Eagle reader rest on comparing a board with the Gerber files that the program
wrote from it. These are the boards we compared. The tables name each maker and license:
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) or
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/), as recorded for its hardware
at the commit below. We commit none of these files, no test reads them, and `fetch.sh`
does not download them. The notes in
[format-notes.md](../../docs/eagle/format-notes.md) say which board shows what.

`SparkFun_Edge` was compared too. Its board is pinned in `boards.tsv` and its Gerber files in
`gerbers.tsv`.

## Boards

| Board | Maker; license | Saved by | Source (repository @ commit, path) | SHA-256 |
|---|---|---|---|---|
| LilyTiny_PB | SparkFun Electronics; CC BY-SA 4.0 | 6.1 | https://github.com/sparkfun/LilyTiny_LilyTwinkle @ b863e94c1c73567f352572f2ce4e589cc7f64d56, `Production/MiniFadePogobed/PB/LilyTiny_PB.brd` | `db0090e0871bd0c45f9856ef4d724d30589c07d2cc3bbecde5c8b9d8705c3649` |
| LilyTiny_PM | SparkFun Electronics; CC BY-SA 4.0 | 6.1 | https://github.com/sparkfun/LilyTiny_LilyTwinkle @ b863e94c1c73567f352572f2ce4e589cc7f64d56, `Production/MiniFadePogobed/PM/LilyTiny_PM.brd` | `fe667b91800b43b96f82aaf9f50856e31da39c489b63ca3607f1683e30aaa229` |
| LilyTiny-Panel | SparkFun Electronics; CC BY-SA 4.0 | 6.1 | https://github.com/sparkfun/LilyTiny_LilyTwinkle @ b863e94c1c73567f352572f2ce4e589cc7f64d56, `Production/LilyTiny-Panel.brd` | `c1b48027c8208da9b99a46091c3c2a98a538d0eb65ba3065aa426b0a5cfcca21` |
| FreeSoc2 panel | SparkFun Electronics; CC BY-SA 4.0 | 6.6.0 | https://github.com/sparkfun/FreeSoc2 @ 7a7a325278c0fb96ba51e05cd0fb847a73feb79f, `Production/v11/SparkFun_FreeSoC2_Panel_v11.brd` | `f69869f55b4ff0899d5113706bdf8e39d422471a5ff087f484767a0fa6ea89ba` |
| CCS811 panel | SparkFun Electronics; CC BY-SA 4.0 | 7.6.0 | https://github.com/sparkfun/CCS811_Air_Quality_Breakout @ 685cb19e78e07ddd8358d685ded96ae59e525e4d, `Production/SparkX_Panel/CCS811-Panel.brd` | `264a54fd7be09e637cc30dcf2c006428fe3342fb616577b63e75e413af7e335d` |
| Qwiic_GRIDEye | SparkFun Electronics; CC BY-SA 4.0 | 7.7.0 | https://github.com/sparkfun/Qwiic_GRIDEye @ 465f70b1e79fbb3b3d0d95e501549b212098c5de, `Hardware/Qwiic_Grideye.brd` | `00876447ecaab0c6428761dc424688f02d8bde18dcc41717273eea9c5ff44e63` |
| Qwiic_Magnetometer_MLX90393 | SparkFun Electronics; CC BY-SA 4.0 | 7.7.0 | https://github.com/sparkfun/Qwiic_Magnetometer_MLX90393 @ 9167ef00efc6b20c69a5dd715c359d926beadd56, `Hardware/Qwiic_MLX90393_Magnetometer.brd` | `7abddbb07fe1208bada10c2d68c684235389f156c33723e4ed917e093b3c0f5f` |
| Qwiic_Hat_for_Raspberry_Pi panel | SparkFun Electronics; CC BY-SA 4.0 | 7.7.0 | https://github.com/sparkfun/Qwiic_Hat_for_Raspberry_Pi @ 398c9a96426808707a5230f6aac4adc2eb47b9eb, `Hardware/Panel/Qwiic_Shield_RaspberryPi-Panel.brd` | `b770a9198e090b5217bc2bef5a8de9984aa547751f8c65e8819f0b1eeb99277d` |
| Qwiic_Proximity_Sensor panel | SparkFun Electronics; CC BY-SA 4.0 | 7.7.0 | https://github.com/sparkfun/Qwiic_Proximity_Sensor @ af01991774b84238a18030e7f02f67c530ec456c, `Hardware/Production/Qwiic Distance Sensor - VCNL4040-Panel.brd` | `4e51dd266e56951e914a3410cad1e46078fc02aa5740309b2f3077f230e68872` |
| Qwiic_Flex_Glove_Controller panel | SparkFun Electronics; CC BY-SA 4.0 | 7.7.0 | https://github.com/sparkfun/Qwiic_Flex_Glove_Controller @ 98ef9c0e35209480c9cf1f5288c5c7142c99c8d5, `Production/Qwiic Flex Glove Controller_Panel-v10.brd` | `c8113f6c4349eb40e160da1fe461daaa03cee51b6bdea1c505c285de7a267cc2` |
| Qwiic_Micro_OLED panel | SparkFun Electronics; CC BY-SA 4.0 | 7.6.0 | https://github.com/sparkfun/Qwiic_Micro_OLED @ 76bbaec02500aeac73f9b519b72564867be50940, `Panel/Qwiic_OLED_Breakout_Panel.brd` | `46db64f6a754fc971d9c61823571caab67b505cdae086572d9b0cbb408332dfa` |
| MAX31855K panel | SparkFun Electronics; CC BY-SA 4.0 | 7.2.0 | https://github.com/sparkfun/MAX31855K_Thermocouple_Breakout @ 521101f6c329c1792c0e60be0e5970714e91ab84, `Production/SparkFun_Thermocouple_Breakout_Panel_v10.brd` | `e6da27e29831110ffe8fa7ed8634a267b100d636e7064a8d1e89a298a02c0160` |
| RTC-Module | SparkFun Electronics; CC BY-SA 4.0 | 7.7.0 | https://github.com/sparkfun/Qwiic_RTC_Module @ 7a591ec26134ed17d743fb25d70210e18e025673, `Hardware/RTC-Module.brd` | `eafe232165fbb500e384fa783cf9fe420af6c838b93ba3d61af390b2dae065a7` |
| Qwiic_IMU_BNO080 panel | SparkFun Electronics; CC BY-SA 4.0 | 7.7.0 | https://github.com/sparkfun/Qwiic_IMU_BNO080 @ b821d9c1c76c2700fa70ade7783cc522cd3cc683, `Hardware/Production/Qwiic_IMU_Bonobo-Panel.brd` | `e0e5cd1053430d70de5e7f597d639c93db6b3ee6abcf2113dd279a2d690d998a` |
| SAMD51_Thing_Plus | SparkFun Electronics; CC BY-SA 4.0 | 7.6.0 | https://github.com/sparkfun/SAMD51_Thing_Plus @ ab67e74cc7acbfd325e5a7e1409f5fb7a99d9869, `Hardware/SAMD51_Thing_Plus.brd` | `aebc9f5b6827b59c3ec870a17432d420edf3cf3e7e7bb34844eb5463512a6c65` |
| BlackBoard panel | SparkFun Electronics; CC BY-SA 4.0 | 9.5.2 | https://github.com/sparkfun/BlackBoard @ d61d4c672e95452646537f1bbb89ff0908d212bb, `Hardware/Production/BlackBoard-Panel.brd` | `883164dc3968c9bb02c00e7f8042e1776526c419081ec1c06ad113900b970dfd` |
| u-blox MAX-M10S | SparkFun Electronics; CC BY-SA 4.0 | 9.6.2 | https://github.com/sparkfun/SparkFun_u-blox_MAX-M10S @ 48faa7a1fa792576929a56a323324d562448b7f1, `Hardware/SparkFun u-blox GNSS MAX-M10S.brd` | `16289091aeac03e4db08def388cd192408334dce68e4334b51dc68b25a18fcd1` |
| Ai_Breakout_RN52 | Acrobotic; CC BY-SA 4.0 | 7.1.0 | https://github.com/acrobotic/Ai_Breakout_RN52 @ ade168353019db4c573ddb388078909bcc21c86b, `pcb/ai_breakout_rn52.brd` | `fa8cee426fcce7f04685149444699b7213a8f06a55e1c21d0caf9426bf3bf828` |
| Ai_Breakout_TXB0108 panel | Acrobotic; CC BY-SA 4.0 | 7.1.0 | https://github.com/acrobotic/Ai_Breakout_TXB0108 @ 5b6fc970112f6bec4e4a6bb58060a69316b51259, `pcb/ai_breakout_TXB0108_panel.brd` | `a6dce4d1c5ab8202dca7e04761571c59b22e325f6eaa803ed47a4eb0749328d6` |
| BESCape | hendersa; CC0 1.0 | 6.5.0 | https://github.com/hendersa/bescape @ 94ae6dc08ab8d0b36ee3023fc522245cd62d41a1, `BESCape.brd` | `182c9cca4f8e6485ec774f3cd7fe637b2dbbce0ba135eb83537931c020e76ac4` |
| Project-Ophiura Switched_I2C | NorthernWidget; CC BY-SA 4.0 | 8.5.1 | https://github.com/NorthernWidget/Project-Ophiura @ 22472bdbec16f6a1d1442d082b865374e9548757, `Switched_I2C/Switched_I2C.brd` | `1c0514fdde0b07e9bac6f0b3e218a5732b226b4b054e4276fa91c45f18e0d246` |
| Project-Ophiura BusBreakout | NorthernWidget; CC BY-SA 4.0 | 8.5.1 | https://github.com/NorthernWidget/Project-Ophiura @ 22472bdbec16f6a1d1442d082b865374e9548757, `BusBreakout_I2C/BusBreakout_I2C.brd` | `292727d89097b2610a71c091fbad6f708bd781121af14bd66b1ae25ce30d09bf` |
| Project-Ophiura BusBreakout Mini | NorthernWidget; CC BY-SA 4.0 | 9.4.2 | https://github.com/NorthernWidget/Project-Ophiura @ 22472bdbec16f6a1d1442d082b865374e9548757, `BusBreakout_I2C_Mini/BusBreakout_I2C_Mini.brd` | `409fc9464863ed500b2db783fa759309f23ce7ec78d969e630285f651b49e725` |
| Project-Ophiura RS485 | NorthernWidget; CC BY-SA 4.0 | 9.1.3 | https://github.com/NorthernWidget/Project-Ophiura @ 22472bdbec16f6a1d1442d082b865374e9548757, `RS485_Breakout/RS485_Breakout.brd` | `03dee931724f0acf3f8a617b61068ff50e5f1cf1656c58561f2a2e390880ea08` |

## Gerber and drill files

The paths are in the repository and at the commit of the board above.

| Board | Maker; license | Path | SHA-256 |
|---|---|---|---|
| LilyTiny_PB | SparkFun Electronics; CC BY-SA 4.0 | `Production/MiniFadePogobed/PB/GerberFiles/LilyTiny_PB.GTL` | `7319dbb716ce67a45908bb8ce761d88751f59199f8f6f996e17d130f850aa903` |
| LilyTiny_PB | SparkFun Electronics; CC BY-SA 4.0 | `Production/MiniFadePogobed/PB/GerberFiles/LilyTiny_PB.GBL` | `5ea4b07acbed5a7c4e41e0855398c6d92e0db5dd9e867fabcc8b3ae5ec2e4792` |
| LilyTiny_PB | SparkFun Electronics; CC BY-SA 4.0 | `Production/MiniFadePogobed/PB/GerberFiles/LilyTiny_PB.GTO` | `a2fa18e963ee4ef6172f239044825a1ca70b65f9f318cc72ec15444b86864a40` |
| LilyTiny_PB | SparkFun Electronics; CC BY-SA 4.0 | `Production/MiniFadePogobed/PB/GerberFiles/LilyTiny_PB.GBO` | `036e19212e5efd596e3ebbab675444728438bb7a73a74e0b86a321f5c5df7a77` |
| LilyTiny_PB | SparkFun Electronics; CC BY-SA 4.0 | `Production/MiniFadePogobed/PB/GerberFiles/LilyTiny_PB.GTS` | `b606af1ee2e77b029ea3483fec909cdeffbe830862ff18437af8b98e3580ea1d` |
| LilyTiny_PB | SparkFun Electronics; CC BY-SA 4.0 | `Production/MiniFadePogobed/PB/GerberFiles/LilyTiny_PB.GBS` | `f3db9dfd0006bddfa5b2a1122a8e90e7054e9f717fd6bbc1dd93da1fe9117fb6` |
| LilyTiny_PB | SparkFun Electronics; CC BY-SA 4.0 | `Production/MiniFadePogobed/PB/GerberFiles/LilyTiny_PB.TXT` | `c785e83821a7f2db83ebf925c1775a4c6006f3842ca9575070ee5a4d61958e0c` |
| LilyTiny_PM | SparkFun Electronics; CC BY-SA 4.0 | `Production/MiniFadePogobed/PM/GerberFiles/LilyTiny_PM.GTL` | `82b842c496af943d1d9bfc1720ef0956ac2275622c721cba76d6bafff6562245` |
| LilyTiny_PM | SparkFun Electronics; CC BY-SA 4.0 | `Production/MiniFadePogobed/PM/GerberFiles/LilyTiny_PM.GBL` | `1d724e4a9e23334411b68527c6f2afa2eff22838e2a71870467ea564084425e5` |
| LilyTiny_PM | SparkFun Electronics; CC BY-SA 4.0 | `Production/MiniFadePogobed/PM/GerberFiles/LilyTiny_PM.GTO` | `9797e8beff08b295e7c1c74a5a649c4777bc094b9058f8f7bcfd2da9ea0eaa93` |
| LilyTiny_PM | SparkFun Electronics; CC BY-SA 4.0 | `Production/MiniFadePogobed/PM/GerberFiles/LilyTiny_PM.GBO` | `1d724e4a9e23334411b68527c6f2afa2eff22838e2a71870467ea564084425e5` |
| LilyTiny_PM | SparkFun Electronics; CC BY-SA 4.0 | `Production/MiniFadePogobed/PM/GerberFiles/LilyTiny_PM.GTS` | `9b97df5736fe782b8b2c89d88903361a1250a02f9e5c0ac272d752948eef99d0` |
| LilyTiny_PM | SparkFun Electronics; CC BY-SA 4.0 | `Production/MiniFadePogobed/PM/GerberFiles/LilyTiny_PM.GBS` | `9b97df5736fe782b8b2c89d88903361a1250a02f9e5c0ac272d752948eef99d0` |
| LilyTiny-Panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/GerberFiles/LilyTiny-Panel.GTL` | `190395cb7825fd5c2502d0699531aa8885a2c174ff67f5d1adafb2e8df36db32` |
| LilyTiny-Panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/GerberFiles/LilyTiny-Panel.GBL` | `8980b81ea7216468b8889f52b3cdb29104d6d9a3c30e4c2752e06ccf0a9d4902` |
| LilyTiny-Panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/GerberFiles/LilyTiny-Panel.GTO` | `91cc8aafdfbf8e3cb73415578ea4026e4a95b540fef1f13e7304206455b7c531` |
| LilyTiny-Panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/GerberFiles/LilyTiny-Panel.GBO` | `1d724e4a9e23334411b68527c6f2afa2eff22838e2a71870467ea564084425e5` |
| LilyTiny-Panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/GerberFiles/LilyTiny-Panel.GTS` | `3a55e7833328f1fae1b19611ec1a6fb3c5d3ed81e018da55cc1d29827f1434ec` |
| LilyTiny-Panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/GerberFiles/LilyTiny-Panel.GBS` | `86534b7875fca690dfa3d13c1adff80ac2d623b7a5268ba1237802345223f28a` |
| FreeSoc2 panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/v11/SparkFun_FreeSoC2_Panel_v11.GTL` | `85d905457d0f6d14a395913190479f165d217f03db573a9b8b266083a178535e` |
| FreeSoc2 panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/v11/SparkFun_FreeSoC2_Panel_v11.GBL` | `1f508e8084607f2b76ec3bc49dc8a506f582eaed0d7384ee2da34d4cda0e34e6` |
| FreeSoc2 panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/v11/SparkFun_FreeSoC2_Panel_v11.GTO` | `deea113ac748040932fb15d13140d3521623760c9d29f0d489b79813c46b0029` |
| FreeSoc2 panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/v11/SparkFun_FreeSoC2_Panel_v11.GBO` | `54156a2a39a0b1a4fcf163767764adc4e01c002f9f02317e539b08497e0ae10d` |
| FreeSoc2 panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/v11/SparkFun_FreeSoC2_Panel_v11.GTS` | `78607b1417195171624892e85d08658b6b78f2fa0f5df96ecd0c9706113742d6` |
| FreeSoc2 panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/v11/SparkFun_FreeSoC2_Panel_v11.GBS` | `3dec575e53cc641c3662ac14d4350169502fee28ab68d9ea9cb9f6b4e4ec45f9` |
| CCS811 panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/SparkX_Panel/CCS811-Panel.GTL` | `2cd886aaea1c4fef153378b8e7fd5c0f1b81e244792f47dc98db020ac63bd48f` |
| CCS811 panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/SparkX_Panel/CCS811-Panel.GBL` | `9f0dca7259e026bb1cb6956abc75f2d97002271d86f175e2c09e994146f6f835` |
| CCS811 panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/SparkX_Panel/CCS811-Panel.GTO` | `24b4f39ee66b715366e900e81efe40ae897484318f6e13349ce7448f3d0d4800` |
| CCS811 panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/SparkX_Panel/CCS811-Panel.GBO` | `7ecbd07fc08fdd63e562c6749a5248e3d606aee010cccbe548e596e8a885d696` |
| CCS811 panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/SparkX_Panel/CCS811-Panel.GTS` | `13b87f1f62e689feca94b78144afaed902ed02012941c1d8df4689d79f9de44c` |
| CCS811 panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/SparkX_Panel/CCS811-Panel.GBS` | `fd64ed4c33c13ee1c21a94997f2be1654040088b525f99b2a23ab8fd252f990f` |
| Qwiic_GRIDEye | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Qwiic_Grideye.GTL` | `9969b8ed4e1c27b8227a86609da0b75a157fd8e9364ea199ccfa68f4f0917f38` |
| Qwiic_GRIDEye | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Qwiic_Grideye.GBL` | `8eccf790a39388489b1d9e32d87fff2f813ee25c6ccf571ad58d2ce40916bc36` |
| Qwiic_GRIDEye | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Qwiic_Grideye.GTO` | `7ad0863eb810a4f77a085d66b64f7e40ff1b55a63ea841051d1dfcf5711cc8d0` |
| Qwiic_GRIDEye | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Qwiic_Grideye.GBO` | `41178e3024eed64f5239db933a9f1882fcd8187e1dc7cab49e53db5fd0afd871` |
| Qwiic_GRIDEye | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Qwiic_Grideye.GTS` | `ba2878110deca9143bed39792414502c6a29921da66683fdeadf017e07ba6772` |
| Qwiic_GRIDEye | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Qwiic_Grideye.GBS` | `425d4b43aa0f1ccc496538101aa3597d287074d3e158e33792c03edc25782ded` |
| Qwiic_Magnetometer_MLX90393 | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Qwiic_MLX90393_Magnetometer.GTL` | `45db2d0a056fa88211af78c7e52fa9df575fafa7a722682d4f7c4da05e03c69e` |
| Qwiic_Magnetometer_MLX90393 | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Qwiic_MLX90393_Magnetometer.GBL` | `f54d6811777aed52571a36b4f452a2dfc299d7b7ec193cc6c4b9a12b34595ab2` |
| Qwiic_Magnetometer_MLX90393 | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Qwiic_MLX90393_Magnetometer.GTO` | `d7e771883fc20567836a9b24d281787e53125527e416ea7a0c7bbf194457941c` |
| Qwiic_Magnetometer_MLX90393 | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Qwiic_MLX90393_Magnetometer.GBO` | `298144d7e078a266846b945ffe12a053b33553e9270a8e2eed78046da0f69412` |
| Qwiic_Magnetometer_MLX90393 | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Qwiic_MLX90393_Magnetometer.GTS` | `3f63d600e4076ad33b334b260c74e594ff52a0eb10fd76a0e85a1b290d6ba487` |
| Qwiic_Magnetometer_MLX90393 | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Qwiic_MLX90393_Magnetometer.GBS` | `87f078a9f32c771a4e19fa64cbc4443fe5e7b06cd348d2be6bdd415f2594abb6` |
| Qwiic_Hat_for_Raspberry_Pi panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Panel/Qwiic_Shield_RaspberryPi-Panel.GTL` | `c8559dad24bdd0318c20f298f0e07a25fd311014a612d5dd44663c329a66947d` |
| Qwiic_Hat_for_Raspberry_Pi panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Panel/Qwiic_Shield_RaspberryPi-Panel.GBL` | `65165c58083eccc4b7653722750f059f41fb24cdcaf107db1ea2c72b96470e54` |
| Qwiic_Hat_for_Raspberry_Pi panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Panel/Qwiic_Shield_RaspberryPi-Panel.GTO` | `b73ec85c71abcd8983881f87fb320c052068c0e9ce4b15da1c8ff65191f2ff61` |
| Qwiic_Hat_for_Raspberry_Pi panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Panel/Qwiic_Shield_RaspberryPi-Panel.GBO` | `b164ba770a7ce66510d2a0fec143f7f5c4496cddb9ac9646f6c9d5734b2d5b35` |
| Qwiic_Hat_for_Raspberry_Pi panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Panel/Qwiic_Shield_RaspberryPi-Panel.GTS` | `2030fc46a44215ab1e050622f2bda5ab44cc2b3f8d5d18f93ab8ea61c4b2ff69` |
| Qwiic_Hat_for_Raspberry_Pi panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Panel/Qwiic_Shield_RaspberryPi-Panel.GBS` | `d61ed0cde94d1f3f8e3ba2c6955a0658ab2056ab0c4abdf0b1de1d9d5771e55b` |
| Qwiic_Proximity_Sensor panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/Qwiic Distance Sensor - VCNL4040-Panel.GTL` | `6f437f4b36edc8596ec20ed57ac81bff0e457889795a7153f43f860348526f3d` |
| Qwiic_Proximity_Sensor panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/Qwiic Distance Sensor - VCNL4040-Panel.GBL` | `8c7d0383310aa31864ad303fcf492277b454daf02a21768f873031430cbcc6c1` |
| Qwiic_Proximity_Sensor panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/Qwiic Distance Sensor - VCNL4040-Panel.GTO` | `44b3bc8867df0c535c2f4896dc956bae6991d1c888d00c0fb9731ac9e920e54b` |
| Qwiic_Proximity_Sensor panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/Qwiic Distance Sensor - VCNL4040-Panel.GBO` | `54d5544b972679ba818a8063ad5025334c30d270e18d8079e74652a5bd571cd4` |
| Qwiic_Proximity_Sensor panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/Qwiic Distance Sensor - VCNL4040-Panel.GTS` | `f4d03b1135f6c8acbd53d406b8e960035eb90c717c42f2840f91d23300740b83` |
| Qwiic_Proximity_Sensor panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/Qwiic Distance Sensor - VCNL4040-Panel.GBS` | `e9ca8fb43bcc6de3e004cb1c8a7bef55c9aa407dd1eb308d0e351e23c9515c49` |
| Qwiic_Flex_Glove_Controller panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/Qwiic Flex Glove Controller_Panel-v10.GTL` | `d8e9b66a8e43de9111ed8a6029d3cb368217209cfa1cbb8963cc27d71c493f9a` |
| Qwiic_Flex_Glove_Controller panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/Qwiic Flex Glove Controller_Panel-v10.GBL` | `1c68126f8259d5bbdc612789e0916047f06df610305bcc5241b857c235755f83` |
| Qwiic_Flex_Glove_Controller panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/Qwiic Flex Glove Controller_Panel-v10.GTO` | `c00bd19d2d11f992db5aef13fb6648eca64ed12d3ca94a0f0e87639681722724` |
| Qwiic_Flex_Glove_Controller panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/Qwiic Flex Glove Controller_Panel-v10.GBO` | `6a4216c63a8e0a49c6e66c4081fc429a26338d92e7beae79f10a6169b6a21d4b` |
| Qwiic_Flex_Glove_Controller panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/Qwiic Flex Glove Controller_Panel-v10.GTS` | `edb4f2c49e7f9d0f12b09b69897925a447e54141d8a747badbe395bbcf005895` |
| Qwiic_Flex_Glove_Controller panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/Qwiic Flex Glove Controller_Panel-v10.GBS` | `13a70acd73f0e2c18e824267481f708a16811020a28c7b2f552f52cd919eaf60` |
| Qwiic_Flex_Glove_Controller panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/Qwiic Flex Glove Controller_Panel-v10.zip` (for its paste layer) | `8411795dbc5bd1a5f3f297ee368dc20e68b53d00ce9e2cb6c393f7c549cda624` |
| Qwiic_Micro_OLED panel | SparkFun Electronics; CC BY-SA 4.0 | `Panel/Qwiic_OLED_Breakout_Panel.GTL` | `133178bd8144bd07db126669e5db6e4f55344ec5cafcf4be011b7500f9ce9aa7` |
| Qwiic_Micro_OLED panel | SparkFun Electronics; CC BY-SA 4.0 | `Panel/Qwiic_OLED_Breakout_Panel.GBL` | `28dc96a55514e44b01bf6515ad3810ba533d5cb37aa97721b8388cc3b47bd738` |
| Qwiic_Micro_OLED panel | SparkFun Electronics; CC BY-SA 4.0 | `Panel/Qwiic_OLED_Breakout_Panel.GTO` | `a0e2c734409bec3eeb6a9847c2ffd8cec9151d03c89566e5e2f915299107d7e4` |
| Qwiic_Micro_OLED panel | SparkFun Electronics; CC BY-SA 4.0 | `Panel/Qwiic_OLED_Breakout_Panel.GBO` | `4e73174ab51bc74124a99df76a7f7c12fdf057f24b1279ee15be334277c05908` |
| Qwiic_Micro_OLED panel | SparkFun Electronics; CC BY-SA 4.0 | `Panel/Qwiic_OLED_Breakout_Panel.GTS` | `9de50652a0808ce05ea63c6f4842cbfac80af04c03722b200ffe70dd1caf0657` |
| Qwiic_Micro_OLED panel | SparkFun Electronics; CC BY-SA 4.0 | `Panel/Qwiic_OLED_Breakout_Panel.GBS` | `b7c6dfe97d360a4125337907b3690ab231c8aefb7bd5d888168c84ca1ddeb384` |
| MAX31855K panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/SparkFun_Thermocouple_Breakout_Panel_v10.GTL` | `1e88fc3de8f18f5a46206e90f7e7eb17b9c7250f54ce8d7182bb5c19f0733a3a` |
| MAX31855K panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/SparkFun_Thermocouple_Breakout_Panel_v10.GBL` | `4cd780ddc584ace282f57bf530415e8fae7b81d61d22a55ce0ceaaeb40b6e041` |
| MAX31855K panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/SparkFun_Thermocouple_Breakout_Panel_v10.GTO` | `090121ce9dce8e27e7013662e2bdfc5a3538a1dff81dcbe6716a5afbf6fb8a0f` |
| MAX31855K panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/SparkFun_Thermocouple_Breakout_Panel_v10.GBO` | `2ac0010bf6095b01abf1187dbedf255c27270ebe0cd4f01531043fb090b7294e` |
| MAX31855K panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/SparkFun_Thermocouple_Breakout_Panel_v10.GTS` | `4c9e1afbde5e1ed2576eb5d9c34e7f1ec367ffba1718891ade186a5e67d01429` |
| MAX31855K panel | SparkFun Electronics; CC BY-SA 4.0 | `Production/SparkFun_Thermocouple_Breakout_Panel_v10.GBS` | `4e1337dff654661e8d5b0884f4f833ee3f6f556824546aab87764bcf98820a65` |
| RTC-Module | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/RTC-Module.GTL` | `80811ce43ab914e4133ee34ecc9c7315e1cd66659827359ea02d690c0f848e85` |
| RTC-Module | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/RTC-Module.GBL` | `0cdd78b8ec73f81f5dd0f7d5773fc843d97e17909685182ee56090b9ae21a667` |
| RTC-Module | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/RTC-Module.GTO` | `f9af6792daff97e0d4e1f63100760d7323d241bcdccdd954c0703fa1adb626e2` |
| RTC-Module | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/RTC-Module.GBO` | `9a2180e966141afd7643b2924b676ab49cfe5e12dc8fcb5ef5003454664967f5` |
| RTC-Module | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/RTC-Module.GTS` | `2481d6df8009bd3335fc15bd999816135fb88e8c13ed11b0ebcbfaa0df793f90` |
| RTC-Module | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/RTC-Module.GBS` | `c6e98276d282a8618415df3995496742f9215eda7a0c25b69847f19efc5511c6` |
| Qwiic_IMU_BNO080 panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/Qwiic_IMU_Bonobo-Panel.GTL` | `164416b33b29912cb69800c32a0429b258301e34204a269834b64b317b8e078f` |
| Qwiic_IMU_BNO080 panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/Qwiic_IMU_Bonobo-Panel.GBL` | `d6b66a244737107593ce63376b831efdfd0a9fe27ae702a187dcc204abbb18e4` |
| Qwiic_IMU_BNO080 panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/Qwiic_IMU_Bonobo-Panel.GTO` | `f09fa1ca82fa8d5fbaeb3a34650fa1f5caad5641eb81ba8a63ffbbd2c284806f` |
| Qwiic_IMU_BNO080 panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/Qwiic_IMU_Bonobo-Panel.GBO` | `9e2cf67a3d0582e49c765d9d48f8ee6f4aececb560c5857a897041c0b41cb0d5` |
| Qwiic_IMU_BNO080 panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/Qwiic_IMU_Bonobo-Panel.GTS` | `44e281e7c26c244461ca8aaad7c3c99de8907321d65d42b2ebf5927c3e745006` |
| Qwiic_IMU_BNO080 panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/Qwiic_IMU_Bonobo-Panel.GBS` | `87d3a2e621984417b45bb623a6c5a08e7eb2bcda970866f0103468c3341ad624` |
| SAMD51_Thing_Plus | SparkFun Electronics; CC BY-SA 4.0 | `Production/SAMD51_Thing_Plus.GTL` | `c3cade18fc377d67f26452d5b4aed61f21ee9de0a5c728906a585edf2f27a341` |
| SAMD51_Thing_Plus | SparkFun Electronics; CC BY-SA 4.0 | `Production/SAMD51_Thing_Plus.GBL` | `9dc5aa323db18d43a16cbf574a51146a7066786442e12b4c97fbb3edd24269db` |
| SAMD51_Thing_Plus | SparkFun Electronics; CC BY-SA 4.0 | `Production/SAMD51_Thing_Plus.GTO` | `09000a19fc8183b221300100fca4dc11646b8765fec2bc30d628c7066e9b432a` |
| SAMD51_Thing_Plus | SparkFun Electronics; CC BY-SA 4.0 | `Production/SAMD51_Thing_Plus.GBO` | `cd8c1fd622a0cd779e2ee0c5b0b2f289acb527f1a21ff5b54067c4681c56a7c4` |
| SAMD51_Thing_Plus | SparkFun Electronics; CC BY-SA 4.0 | `Production/SAMD51_Thing_Plus.GTS` | `1347522f87b44ec19521061b0a9b09af3f899c82a0ecadaea9aa0b9366724cfe` |
| SAMD51_Thing_Plus | SparkFun Electronics; CC BY-SA 4.0 | `Production/SAMD51_Thing_Plus.GBS` | `14f3291dd53f4b263fb4a88fa5101ffab6cd4c0449dd3ff54b9d924a62ea2166` |
| BlackBoard panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/BlackBoard-Panel.GTL` | `5314ea2d75100d45d9a41ed0a57ae21929c56b2d781062a27065f13c8ebabb5c` |
| BlackBoard panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/BlackBoard-Panel.GBL` | `22aca86e9ae063f345e281017aeebd4753cf1cb3c053fb7ed074258acbf2c9c9` |
| BlackBoard panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/BlackBoard-Panel.GTO` | `bbd42116430ecb966985d5561d1be3822f29579b509a6890b564fcfb9dfe5718` |
| BlackBoard panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/BlackBoard-Panel.GBO` | `d04304f038e0da1d3eba7e6e116fe3178b4c0dec4af5357a7a2f7a51174a0983` |
| BlackBoard panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/BlackBoard-Panel.GTS` | `900a20532e318313663fcd8d7c2a287006b26680fc57aaf1b3c9ab61f8be1960` |
| BlackBoard panel | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/Production/BlackBoard-Panel.GBS` | `f26d3c17c5456e03d2b18c70ae25d293d6d73f17fe04bee1f6a95f03527137e4` |
| u-blox MAX-M10S | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/SparkFun u-blox GNSS MAX-M10S.GTL` | `db7f53a94904e9e94290e735823be061a0c5fae7816417c773ab1cbf28d728bf` |
| u-blox MAX-M10S | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/SparkFun u-blox GNSS MAX-M10S.GBL` | `2b77815991a2c5fd2ca176ff3110377fdc1ba43d4d29f16022aa409933c16f71` |
| u-blox MAX-M10S | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/SparkFun u-blox GNSS MAX-M10S.GTO` | `6661c5604daa1ea479d714530466d155d422080c16e887d4100a80b283127269` |
| u-blox MAX-M10S | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/SparkFun u-blox GNSS MAX-M10S.GBO` | `ae1d2807c755baa7022e7bdc9ac9fbd48b0f236f9e2806dffb9a229f800a2790` |
| u-blox MAX-M10S | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/SparkFun u-blox GNSS MAX-M10S.GTS` | `ca03cdd3a994564d3f06e2178e93cd3f58ebcd32193fa2e519d8d7f557b3b1a7` |
| u-blox MAX-M10S | SparkFun Electronics; CC BY-SA 4.0 | `Hardware/SparkFun u-blox GNSS MAX-M10S.GBS` | `46587c74c8a51e18910a3aaf609e17146889ed1c70474356cafde2f166417a4c` |
| Ai_Breakout_RN52 | Acrobotic; CC BY-SA 4.0 | `pcb/fab/gerbers/ai_breakout_rn52.gbo` | `1617d6c8be1e8b04e184369a14f4888d0e8e829f14d077a2d97016fcdf67856a` |
| Ai_Breakout_RN52 | Acrobotic; CC BY-SA 4.0 | `pcb/fab/gerbers/ai_breakout_rn52.gto` | `77230c8229d35a136a5b42f8e7edbd8e797dd0f4a8f9bd8a8d0b2435688ae917` |
| Ai_Breakout_TXB0108 panel | Acrobotic; CC BY-SA 4.0 | `pcb/fab/gerbers/ai_breakout_TXB0108_panel.gbo` | `7b309f3e65a6a8a66b1b00aaf4a5006ae61aa6bdf696a1cb6c00f526ea14c5c8` |
| Ai_Breakout_TXB0108 panel | Acrobotic; CC BY-SA 4.0 | `pcb/fab/gerbers/ai_breakout_TXB0108_panel.gto` | `b244249002769039f73c4990e392e9a52c48f57bfa17b8b15b7ed8f0fd7d94ef` |
| BESCape | hendersa; CC0 1.0 | `Gerber/BESCape.GBO` | `7cc247e92cf5d1fe640ff352789d8b2385c037aae95769701302125a66f15af2` |
| BESCape | hendersa; CC0 1.0 | `Gerber/BESCape.GTO` | `bad54cec73d6a2f9e68d7d39ab4ec0f14fcb7d98139d06c461730ee2f073f8d3` |
| Project-Ophiura Switched_I2C | NorthernWidget; CC BY-SA 4.0 | `Switched_I2C/Switched_I2C_Gerbers/Switched_I2C.GBO` | `89998d717dd016b573e24f3d2aac8d3c06ee96fcab942c202ad283876eb9e38c` |
| Project-Ophiura Switched_I2C | NorthernWidget; CC BY-SA 4.0 | `Switched_I2C/Switched_I2C_Gerbers/Switched_I2C.GTO` | `a4def06f7544fb9383ef49bb789f3175f61dd548bd274908a4a96cc33b45da70` |
| Project-Ophiura BusBreakout | NorthernWidget; CC BY-SA 4.0 | `BusBreakout_I2C/BusBreakout_I2C_Gerbers/BusBreakout_I2C.GBO` | `0807131c02d8cc847e409b3155d7cde7401ec9ab8da251ba87a2baafc87eb58a` |
| Project-Ophiura BusBreakout | NorthernWidget; CC BY-SA 4.0 | `BusBreakout_I2C/BusBreakout_I2C_Gerbers/BusBreakout_I2C.GTO` | `44fd265b469f7412f7ef1108d2bd799aeaf1ceab889c2bacf7a9b7fd95fac553` |
| Project-Ophiura BusBreakout Mini | NorthernWidget; CC BY-SA 4.0 | `BusBreakout_I2C_Mini/BusBreakout_I2C_Mini_Gerbers/BusBreakout_I2C_Mini.plc` | `390ebaba946155f019281611cb7968b97683b2951506a176866d4061641ef6ac` |
| Project-Ophiura BusBreakout Mini | NorthernWidget; CC BY-SA 4.0 | `BusBreakout_I2C_Mini/BusBreakout_I2C_Mini_Gerbers/BusBreakout_I2C_Mini.pls` | `2f5912e0a63e360f07f92c2f6d71241b9389f14208ca783145ba6ae0fb5ff0f8` |

# Fritzing sources

We read Fritzing sketches (`.fzz` and `.fz`). This page records which descriptions and files we learned from. See the [reader plan](plan.md) and [what we read](../support/fritzing.md).

## Verification status: December 24, 2026

We searched the public code-hosting site on December 24, 2026 for repositories that hold sketches and state a license that we accept.

On December 25, 2026 we downloaded the 18 sketches that the plan cites once more, for the areas that keep copper out. All 18 had the SHA-256 below.

### What we never read

- **Fritzing's program code.** It is GPL, so [LEGAL.md](../../LEGAL.md) forbids it. We opened no file, page, or wiki of its repository, and no documentation generated from its code. One search result was such a documentation copy; we did not open it.
- **Any other program that reads or writes sketches**, whatever its license.
- **The drawings of Fritzing's parts library.** We opened one file of its repository, the license:

| File | Repository | Commit | Text |
|---|---|---|---|
| `LICENSE.txt` | `fritzing/fritzing-parts` | `27535f2fd02097be9bed229b75aa8e9be282a4a0` | "All graphics and documentation of Fritzing are licensed under Creative Commons Attribution-ShareALike 3.0 Unported." |

That is CC BY-SA 3.0. CONTRIBUTING.md accepts CC BY-SA 4.0 for third-party boards, not 3.0. We commit no part of the library, and the reader has no copy of its drawings built in. When a sketch uses a library part, the file does not carry the drawing, so we have no pads for it, and a note says so.

### Published documentation

| Page | Terms as found | Decision |
|---|---|---|
| Pages on `fritzing.org` | The site answered every request with status 403, so we could not read the pages or their terms | Not used |
| [SVG 1.1 (Second Edition)](https://www.w3.org/TR/SVG11/), W3C | [W3C Document License](https://www.w3.org/copyright/document-license-2023/): "To facilitate implementation of the technical specifications set forth in this document, anyone may prepare and distribute derivative works and portions of this document in software" | Used for the part drawings, which are plain SVG |
| [CSS 2.1](https://www.w3.org/TR/CSS2/), W3C | Its copyright line links to the W3C's document use rules, as for SVG 1.1 | Used for units of length and for style sheets in part drawings |
| PKWARE's APPNOTE.TXT 6.3.10 (ZIP) | See [LEGAL.md](../../LEGAL.md#zip-archives) | Used for the `.fzz` container, under the terms recorded there |

What we took from SVG 1.1:

| Section | Quoted words | Used for |
|---|---|---|
| [7, coordinate systems](https://www.w3.org/TR/SVG11/coords.html) | "the positive x-axis pointing towards the right, the positive y-axis pointing down" | Direction of Y in drawings |
| [7.8, preserveAspectRatio](https://www.w3.org/TR/SVG11/coords.html#PreserveAspectRatioAttribute) | "xMidYMid (the default) - Force uniform scaling" | Scale of a drawing whose size and `viewBox` differ in shape |
| [7.6, transform](https://www.w3.org/TR/SVG11/coords.html#TransformAttribute) | "matrix(<a> <b> <c> <d> <e> <f>), which specifies a transformation in the form of a transformation matrix of six values" | Transforms |
| [11.3 and 11.4, painting](https://www.w3.org/TR/SVG11/painting.html) | `fill`: "Initial: black"; `stroke`: "Initial: none"; `stroke-width`: "Initial: 1"; `fill-rule`: "Initial: nonzero" | What a shape without these attributes covers |
| [8.3, path data](https://www.w3.org/TR/SVG11/paths.html) and [F.6, arcs](https://www.w3.org/TR/SVG11/implnote.html#ArcImplementationNotes) | "uppercase means absolute coordinates, lowercase means relative coordinates" | Paths |
| [10.9, text-anchor](https://www.w3.org/TR/SVG11/text.html) | "Value: start \| middle \| end \| inherit Initial: start" | Anchor of a text |

What we took from CSS 2.1:

| Section | Quoted words | Used for |
|---|---|---|
| [4.3.2, lengths](https://www.w3.org/TR/CSS2/syndata.html#length-units) | "1in is equal to 2.54cm"; "the points used by CSS are equal to 1/72nd of 1in" | Sizes of drawings |
| [5.8.3, class selectors](https://www.w3.org/TR/CSS2/selector.html#class-html) and [5.2.1, grouping](https://www.w3.org/TR/CSS2/selector.html#grouping) | "When several selectors share the same declarations, they may be grouped into a comma-separated list" | Which shapes a style sheet paints. We leave those shapes out and don't apply the sheet |

## Published sketches

We keep a sketch only when its own repository states CC0 1.0, CC BY 4.0, or CC BY-SA 4.0. We downloaded each file outside this repository, at the commit below, and commit none of them, no part of them, and no drawing taken from them. The boards in `crates/fritzing/tests/boards` are our own, written by hand.

A sketch may carry copies of part drawings that its author took from the parts library or changed. That is one more reason to commit none of these files.

Raw URL form: `https://raw.githubusercontent.com/<repository>/<commit>/<path>`.

### Sketches that the plan cites

| Short name | File | Repository | License (as stated) | Commit | SHA-256 |
|---|---|---|---|---|---|
| adapter | `fritzing/opz_artnet_adapter.fzz` | `iFreilicht/opz_artnet_adapter` | CC0 1.0 | `834caa04d11138865a1a439fcba63dac8074d57b` | `337ebc7a8af91dc38314799e2269afd1423fef0b199a666c6a3cb55118754d19` |
| connector-fz | `examples/ESP32-3-connector.fz` | `nakomis/pcbprinter` | CC0 1.0 | `1ad2941b5ebe093a3304a68b0db9ef9e49a3b1e8` | `9929aa3ea673f3331edf277a84923bc0747445580e18514662912f205c6f87f7` |
| connector | `examples/ESP32-3-connector.fzz` | `nakomis/pcbprinter` | CC0 1.0 | `1ad2941b5ebe093a3304a68b0db9ef9e49a3b1e8` | `7ba4961b543acea4219e5e6fe5cd499afab0ac2f2d6ab1e7102eb493225f5d81` |
| controller-small | `handkontroll_full_schematic_pcb_small_JSTs.fzz` | `robotikklinja/handkontroll` | CC0 1.0 | `851c127f2d9aef8561eeb6148cc3e34c4d9fa775` | `3ec216786e2d1fd1d880f3a47d19316128f94cd2b5fff95c305a7f547f4e3990` |
| controller-pcb | `handkontroll_full_schematic_pcb.fzz` | `robotikklinja/handkontroll` | CC0 1.0 | `851c127f2d9aef8561eeb6148cc3e34c4d9fa775` | `ba2702987351f8795ce3471eb0be009b0c9389b86ff85e562a8b46a036b55636` |
| synth | `development_docs/fritzing_docs/layout.fzz` | `JordanAceto/DIY_Synth_Workshop_2020` | CC BY 4.0 | `25073dfd0a824d79b7fd1c4962f1cd96038118f5` | `8373c5ffc74905e700273ec79ddc6c4476a37ea56bb9b13feae449245941c931` |
| lamp-c | `hardware/PiLone rev C.fzz` | `mathieubolla/PiLone` | CC BY-SA 4.0 | `42c5eb2d6195fd1f727f44b0bf688c8213133367` | `5bb7bec6e4ac7232f7c06aa71d0b88c9c0bee225b329ad224a90ec42294194ae` |
| lamp-strips | `hardware/PiLone rev C with strips.fzz` | `mathieubolla/PiLone` | CC BY-SA 4.0 | `42c5eb2d6195fd1f727f44b0bf688c8213133367` | `99d23e51751abf8b7949c6872c2933164ff0d610f5a55d01118ea593e714ce80` |
| lamp-e | `hardware/PiLone rev E 3v low spec.fzz` | `mathieubolla/PiLone` | CC BY-SA 4.0 | `42c5eb2d6195fd1f727f44b0bf688c8213133367` | `4ca390328a84f7a2696189717afadf9541f8037c3bacf938b63f03002d9bf9ce` |
| stopwatch | `electronics/EEI-Stopwatch.fzz` | `mgesteiro/EEI-Stopwatch` | CC BY-SA 4.0 | `3c5d00696b9ff3a51a8639b65a6e17ce9495bb65` | `ba0143870c29f3ea8825dab6fba0c5b73c1ee04a0a1ba54393ee9c714f30ffa2` |
| driver-board | `TMC2130-breakout-board.fzz` | `RRAlex/TMC2130_PCB` | CC BY-SA 4.0 | `6490e444253aa3a26a94fefa4c5b25f2597a993f` | `90188a91abfabbd35e227f73d266abc4c964a73da704ac3cc2e4ee6719e64acd` |
| doorbell | `doorbell_notifier.fzz` | `dalgibbard/doorbell_notifier` | CC0 1.0 | `7357508edcf1b6ca1e7246a6a0c56a1c4bea4196` | `4a318dfa77b69192ad9ea25376ac0727e0bf631e6a2e419ad8677a13941f6f57` |
| rover | `UnitRoverSchem.fzz` | `FreedomRoverUnits/ProposalRoverSchematic` | CC0 1.0 | `64ba50132a8497812f17d48171a59011296f77a0` | `23f31ca9c676f4a1f57c6ce869bc5383b09a594cfa1c908b577ce9bdcfea2abd` |
| steppers | `schemas/steppers.fzz` | `mgesteiro/steppers` | CC BY-SA 4.0 | `024e788b938865410cef795f737f17a36ebe4cb0` | `cdb2e85d3b5005fe6516e9da5115829052e5938b4427df1322d1cc995df2892d` |
| controller-all | `handkontroll_full_schematic_all_components.fzz` | `robotikklinja/handkontroll` | CC0 1.0 | `851c127f2d9aef8561eeb6148cc3e34c4d9fa775` | `84e1894aaec635f0dc4af9f8c72271259a986e0a36cece34d0f4a879567143e8` |
| controller-4 | `handkontroll_full_schematic_pcb_4_buttons.fzz` | `robotikklinja/handkontroll` | CC0 1.0 | `851c127f2d9aef8561eeb6148cc3e34c4d9fa775` | `9a86368d74168f5f1bfd4d234aab6fd128a93f10fb45f846b2451a283f444be8` |
| controller-4-auto | `handkontroll_full_schematic_pcb_4_buttons_auto_test.fzz` | `robotikklinja/handkontroll` | CC0 1.0 | `851c127f2d9aef8561eeb6148cc3e34c4d9fa775` | `f196b1af4920c7656e057cf2d7554ee2a909564ecae29cfab33e683a282e2c75` |
| controller-auto | `handkontroll_full_schematic_pcb_auto.fzz` | `robotikklinja/handkontroll` | CC0 1.0 | `851c127f2d9aef8561eeb6148cc3e34c4d9fa775` | `cf3d91b6820e826f03ca6fe70d2d38815cf92ad5d2c9d8dec6ab221bc3a14388` |

### Sketches we only counted

We used these to see how often a form occurs: which kinds of parts, layers, and drawings appear.

| File | Repository | License (as stated) | Commit | SHA-256 |
|---|---|---|---|---|
| `microcar.fzz` | `astromikemerri/Microcar` | CC0 1.0 | `112097344c8d99de15314100c225cebdb40be2c0` | `5d16a3cbfa2c0028b953a6e84189e05e7e8afa9415928934154111cb93ede9bc` |
| `XIAOGPT.fzz` | `astromikemerri/XIAOGPT` | CC0 1.0 | `d31ca7ea9f9a2914e3dfce9f85cea1c1b30ee9fb` | `66a8523c8b4fa5c1ecf9c82e45785d8ccdc5792aa0bf91c4e55c42b361a41897` |
| `Fritzing schematics/kinowheels_receiver_sbus.fzz` | `bryanrandell/Kinowheels_3-Axis_wireless_for_DJI_Ronin` | CC0 1.0 | `d89f602dc593e36707a75a447a82850258d6224a` | `98b66ec38ef3d0bd433289912d9b9ba19f33eb064e7178713c621f3812634b8d` |
| `Fritzing schematics/kinowheels_transmitter_due.fzz` | `bryanrandell/Kinowheels_3-Axis_wireless_for_DJI_Ronin` | CC0 1.0 | `d89f602dc593e36707a75a447a82850258d6224a` | `ad825df398946bab27ccbc80d2a631bf641dfa0ce63341bfb533b3c79aaae42a` |
| `Fritzing schematics/sbus_receiver_debug_lcd.fzz` | `bryanrandell/Kinowheels_3-Axis_wireless_for_DJI_Ronin` | CC0 1.0 | `d89f602dc593e36707a75a447a82850258d6224a` | `87bac9a37b48b9a3082b00eeea544543a35e5652b226cade23c4732ac44ab40d` |
| `BP35A1_Wi-SUN/Untitled Sketch.fzz` | `houtbrion/fritzing-parts` | CC0 1.0 | `623e28ef89beabb7c58e485389366116fe0fb893` | `df3e17ba4d6625cb33002c58133674a72f3319f73389a648e18c2bc69c2c483c` |
| `BMP085_LCDI2C_UNO/BMP180_I2Clcd_UNO.fzz` | `ismailsakdo/arduino` | CC0 1.0 | `fac84dec6ed7141f1d7f997b968afc2fcf78db16` | `1b0824f5dd94dd2874ba7ee8750a767eee255d820605d2acf8b792f6f0fd5777` |
| `ESP01_BMP180_UNO_THINGSPEAK/ESP01 BMP180 THINGSPEAK.fzz` | `ismailsakdo/arduino` | CC0 1.0 | `fac84dec6ed7141f1d7f997b968afc2fcf78db16` | `67353763c46abf7e51ea6738c37c0cb13ff9124b41586778991082099de912c6` |
| `LCD_MAX30100/Diagram/MAX30100 LCD.fzz` | `ismailsakdo/arduino` | CC0 1.0 | `fac84dec6ed7141f1d7f997b968afc2fcf78db16` | `7522389169e39ac29056d9dbec0e85da04055d3d43a9de93db2d263ef13357f6` |
| `LCD_MAX30100_HC05/Diagram/MAX30100 HC05 LCD.fzz` | `ismailsakdo/arduino` | CC0 1.0 | `fac84dec6ed7141f1d7f997b968afc2fcf78db16` | `c150587e486cbfc3cfac2398ce582089c5bf2220999aad3d98a73f2f770ad263` |
| `LCD_RTC1302_MAX30100_SD/Diagram/DS1302_RTC_LCD_SD_MX30100.fzz` | `ismailsakdo/arduino` | CC0 1.0 | `fac84dec6ed7141f1d7f997b968afc2fcf78db16` | `59f177b85266cf6fd03c1c50945837bab9e948679862d3336b0f7aa861bd82ab` |
| `LCDwatch_DS1302_RTC/DS1302_RTC_LCD.fzz` | `ismailsakdo/arduino` | CC0 1.0 | `fac84dec6ed7141f1d7f997b968afc2fcf78db16` | `573f0b58e7250f62e0c4d3b9168f5094a8a8d5b5637e4f760eb5a24e293eda28` |
| `NANO_ESP01_AHT10_THINGSPEAK_BatteryTest18650/ESP01_AHT10_THINGSPEAK.fzz` | `ismailsakdo/arduino` | CC0 1.0 | `fac84dec6ed7141f1d7f997b968afc2fcf78db16` | `a1e7765a5d32781e34906bc1279711a296bcf553431644cb207d3705dcd7f4c6` |
| `WEMOSD1_BMP180_ThingSpeak/WEMOS_BMP_LCD.fzz` | `ismailsakdo/arduino` | CC0 1.0 | `fac84dec6ed7141f1d7f997b968afc2fcf78db16` | `2b7c11bc76ad2af8732cbc143e943ea3fce6ef530e97a465cee246b6457210da` |
| `wiring.fzz` | `mrouillard/arduino_safe_lock` | CC0 1.0 | `abeaad72bc4890b474bc9f606b40f585299fe498` | `f9f2008c4be8b5aa86d0aeecce43975d87e82a8f1a7d0e8684d832cfa28dce75` |
| `anemometer/Anemometer.fzz` | `nugentlab/3DPAWS_Hawaii` | CC0 1.0 | `948511bbc2041e85f8b4258a246ccc63d9935d41` | `ee4d45ab9e029c12f4a3c4cd031ed7525fc2b2567bcb3518a2e5e02674dfea9b` |
| `lightsensor/Light Sensor.fzz` | `nugentlab/3DPAWS_Hawaii` | CC0 1.0 | `948511bbc2041e85f8b4258a246ccc63d9935d41` | `1f8ba4b54076d45c3cb9057a7166cf9fee139556d1b8bf07e4adcd2dea8e5144` |
| `raingauge/rain_gauge.fzz` | `nugentlab/3DPAWS_Hawaii` | CC0 1.0 | `948511bbc2041e85f8b4258a246ccc63d9935d41` | `90a52dce6ed5e2ddbae7e117163eefb449c9df2683d6cfd4abc3e4a2f1c57313` |
| `Automated Watering System Device ciruit/automated-watering-system.fzz` | `RatiaSB/automated-watering-system` | CC0 1.0 | `ac0204bf51cb2d7f2905f03280e89cc689bb896e` | `447c3507c7378b8e571f24a6f9520e3e34f0a2bb214d3998b2dd0d8fa4fc8ff2` |
| `handkontroll_full_schematic.fzz` | `robotikklinja/handkontroll` | CC0 1.0 | `851c127f2d9aef8561eeb6148cc3e34c4d9fa775` | `edb05b26c352ae926b96d6a69d124b008d207dffa649a030a8579ebe8bb27e53` |
| `03-Funcoes-Arduino/I2C/DS1621.fzz` | `Franzininho/franzininho-docs` | CC BY-SA 4.0 | `7ef5d6fab64c1b36d861f462299e6ccd3470eb17` | `f4f0c80d7b4a8f726ca88de8665f00c496fd57622b77b6246dfa859132b678d1` |
| `05-Exemplos de projetos/Controle Jogo Google Chrome (dinossauro)/circuitoFritzing.fzz` | `Franzininho/franzininho-docs` | CC BY-SA 4.0 | `7ef5d6fab64c1b36d861f462299e6ccd3470eb17` | `ef0df61577898539677a7bdc864831f59eb5e7d7e4cf46a5d10bc448f58a713e` |
| `05-Exemplos de projetos/Semaforo/semaforo.fzz` | `Franzininho/franzininho-docs` | CC BY-SA 4.0 | `7ef5d6fab64c1b36d861f462299e6ccd3470eb17` | `0e4f2685549c8208d37cff87cd7812487de9169fcbe1c4f094e07ea5c568b3e4` |
| `05-Exemplos de projetos/Sensor-luz-LDR/circuitoLDR.fzz` | `Franzininho/franzininho-docs` | CC BY-SA 4.0 | `7ef5d6fab64c1b36d861f462299e6ccd3470eb17` | `94bc2bf6753349498ed5425f8606b03b93abe94b244690344e1f2210dfd4b958` |
| `Fritzing/Voice Assistant W48 verkürzte Kabelwege.fzz` | `GpsM2/TischfernsprecherW48-Voice-Assistant` | CC BY-SA 4.0 | `4d0cf40aeabfd7a56097e8b329607c28cc762604` | `aed8505e25b74e21f911652bd413e415b8a553829e46f61ae2e37daec6d23623` |
| `examples/MakerBuddy-IoT-Kit-starter.fzz` | `MakerBuddy/MakerBuddy-IoT-Kit-Fritzing-Parts` | CC BY-SA 4.0 | `1e3f3058bc822d05cdb75bd8c7a3b757a50cc69c` | `b99005f2ab3edca81c8e05de3869b26dd03c5faae1f0538c2031d4bde8da02d9` |
| `examples/MakerBuddy-IoT-Kit-wiring.fzz` | `MakerBuddy/MakerBuddy-IoT-Kit-Fritzing-Parts` | CC BY-SA 4.0 | `1e3f3058bc822d05cdb75bd8c7a3b757a50cc69c` | `4196d2e4c4374362716f2b9c45f16fe9853eb7f9a3bea17ed2b105627a33c14a` |
| `hardware/PiLone rev C 3v low spec.fzz` | `mathieubolla/PiLone` | CC BY-SA 4.0 | `42c5eb2d6195fd1f727f44b0bf688c8213133367` | `751b69ea9dbb138d84c77365ca316a7b2939ccd5f35b4be058546c629e9babaa` |
| `hardware/PiLone rev D 3v low spec.fzz` | `mathieubolla/PiLone` | CC BY-SA 4.0 | `42c5eb2d6195fd1f727f44b0bf688c8213133367` | `8bc2caf9926b6942c9acbe18641d812c9e6e095bdddbc80757a1885b6bd5dd82` |
| `electronics/bluetooth/bluetooth.fzz` | `mgesteiro/escornabot-Brivoi-DIY` | CC BY-SA 4.0 | `7b968469d533b6673b49c9152833b7982bd07a85` | `6c009e102c6642e3e48e60f21211690708896dcd04bd90340cc5eb1eedb7193b` |
| `electronics/connections/connections.fzz` | `mgesteiro/escornabot-Brivoi-DIY` | CC BY-SA 4.0 | `7b968469d533b6673b49c9152833b7982bd07a85` | `774407a807df156df5a3bdea5198bc8aa70cfec47c0d62bce90a99a37d568509` |
| `28BYJ-48-driver_and_motor.fzz` | `mgesteiro/fritzing-parts` | CC BY-SA 4.0 | `56ef4f1b691add1d75309e99323f0a1054da24ab` | `d31053b55fcea7c8fde4cbcca6c60f5de3aabf97be33ccdc16c046c6750e955b` |
| `connections/connections.fzz` | `mgesteiro/safe-box-game` | CC BY-SA 4.0 | `4ce441e64675b33eedb3b08b509dcbce0366f74a` | `6dce1bf5a8da74c7ed443912f56e0befffd49e52e93e5786d3ff589e40be0a17` |
| `Electrónica/Luci_conexións.fzz` | `roboteach-es/escornabot-luci` | CC BY-SA 4.0 | `e24409889f1fba1a76e7b8d73db892484c0a3938` | `58cf8b81459d586c88f81980beb49a079c48c2dc73826384dcbed121ce4e48ee` |
| `schematic/light-mixer-encoders.fzz` | `roboteach-es/light-mixer` | CC BY-SA 4.0 | `3e471dc8bc9522c0f35196a4873dfa0037b595c0` | `1b98efb7064f47ea608fee0c64b42cc8e939f447d211e32d9cb6d547393467dd` |
| `schematic/light-mixer.fzz` | `roboteach-es/light-mixer` | CC BY-SA 4.0 | `3e471dc8bc9522c0f35196a4873dfa0037b595c0` | `3595ac9c95b9d824125422f5994789cd596514d467950cdc40ed519de6045a8e` |

Not accepted: sketches from repositories with a GPL or AGPL license, a non-commercial term, or no stated license, and repositories that hold only parts.

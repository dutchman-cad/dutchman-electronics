Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

A sketch written by hand, not saved from Fritzing. The tests pack the three files into a .fzz
archive in memory.

One unit of the sketch is 1/90 inch, with Y down. Places below are in millimeters from the lower
left corner of the board, with Y up.

- The board is 25.4 x 12.7, with two copper layers. Its upper left corner is at 9, 18 units.
- The part "demo-part" has three pins. Pins 1 and 2 have a hole of 0.889 in a pad of 1.905. The
  pad of pin 1 is square. Pin 3 is a pad of 1.524 x 1.016 without a hole, on the top only. Pins 1
  and 3 are joined inside the part.
- U1 (top, not turned): pin 1 at 6.35, 7.62; pin 2 at 11.43, 7.62; pin 3 at 8.89, 9.144.
- U2 (bottom, mirrored): pin 1 at 21.59, 7.62; pin 2 at 16.51, 7.62.
- U3 (top, turned by 270 degrees counter-clockwise): pin 1 at 10.16, 6.9144.
- R1 is a library part that the file does not carry.
- A trace on the top, 0.6096 wide, runs from pin 2 of U1 to a via at 14.3933, 7.62, with a hole of
  0.4 and a diameter of 1.0. A trace on the bottom, 2.032 wide, runs from there to pin 2 of U2.
- A net label SDA is tied to pin 2 of U1 in the schematic view.
- A hole of 3.2 at 2.54, 10.16.
- A copper fill on the bottom from 0.8467, 6.7733 to 13.5467, 11.8533, with one opening.
- The text TOP on the top and LOW on the bottom, both at 8.1844, 9.8496.
- A silkscreen triangle, an area that keeps copper out, and a breadboard.

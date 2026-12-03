Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

We compressed the 13 ASCII bytes ISO-10303-21; with zlib, then flipped the
last checksum bit. The decoder produces 13 bytes before rejecting the checksum.
This tiny regression represents failed decompression attempts consuming output.

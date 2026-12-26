Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Hand-written Eagle XML arithmetic fixture, not a program export.
Every rectangle has corners (1,2) and (5,4) mm, midpoint (3,3), area 8 mm2.
The plain top-silk rectangles have turns R90, R180, R270, and R45.
At R90 the corners are (4,1), (4,5), (2,5), and (2,1).
At R180 they are (5,4), (1,4), (1,2), and (5,2).
At R270 they are (2,5), (2,1), (4,1), and (4,5).
At R45 the first corner is (2.2928932188,0.8786796564).
Part T at (10,20), R90, has the same local R90 rectangle: first corner (9,24).
Part B at (10,20), MR90, has the same local R90 rectangle: first corner (11,24)
on bottom silk. Their other corners follow by rotating and mirroring the R90 list.
A copy on layer 29 checks the shared mask path; a rectangle without rot retains
its old corners (1,2), (5,2), (5,4), and (1,4).
Tolerance: 0.001 mm, 0.001 mm2, and 0.001 degree.

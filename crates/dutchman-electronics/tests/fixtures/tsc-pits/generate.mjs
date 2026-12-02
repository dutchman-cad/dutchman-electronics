// Run from an offline installation of the versions listed in README.txt.
import { ChipBody } from 'jscad-electronics';
import { renderToJscadModel } from 'jscad-fiber/model';
import jscad from '@jscad/modeling';
const cases = [
  ['soic8', { center: {x:0,y:0,z:0.125}, width:2.915, length:4.61, height:1 }],
  ['msop8', { center: {x:0,y:0,z:0.1}, width:3, length:3, height:1.1,
    heightAboveSurface:0.1, taperRatio:0.09, notchRadius:0.35 }],
  ['sot23', { center: {x:0,y:0,z:0}, width:1.3, length:2.9, height:1.1 }],
  ['sot23_5', { center: {x:0,y:0,z:0}, width:1.6, length:2.9, height:1.2 }],
];
console.log(JSON.stringify(cases.map(([footprint, props]) => {
 const {geometries} = renderToJscadModel(ChipBody(props), jscad);
 return {footprint, props, faces: jscad.geometries.geom3.toPolygons(geometries[0]).map(p=>p.vertices)};
})));

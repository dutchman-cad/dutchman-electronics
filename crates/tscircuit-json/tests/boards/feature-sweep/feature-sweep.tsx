// Original CC0 test board made for Dutchman Electronics.
export default () => (
  <board width={100} height={80} thickness={2} layers={4} routingDisabled>
    <cutout shape="rect" pcbX={-40} pcbY={28} width={6} height={4} />
    <cutout shape="circle" pcbX={-30} pcbY={28} radius={2} />
    <cutout shape="rect" pcbX={-20} pcbY={28} width={6} height={4} pcbRotation={30} />
    <cutout shape="polygon" points={[{x: -10,y:26},{x:-6,y:26},{x:-8,y:30}]} />
    <hole shape="pill" pcbX={10} pcbY={-28} width={4} height={2} />
    <hole shape="oval" pcbX={20} pcbY={-28} width={4} height={2} />
    <hole pcbX={0} pcbY={28} diameter={2} />
    <platedhole shape="circle" pcbX={-40} pcbY={15} holeDiameter={1} outerDiameter={2} />
    <platedhole shape="pill" pcbX={-30} pcbY={15} holeWidth={1} holeHeight={3} outerWidth={2} outerHeight={4} />
    <platedhole shape="oval" pcbX={-20} pcbY={15} holeWidth={3} holeHeight={1} outerWidth={4} outerHeight={2} />
    <platedhole shape="circular_hole_with_rect_pad" pcbX={-10} pcbY={15} holeDiameter={1} rectPadWidth={4} rectPadHeight={3} pcbRotation={30} />
    <platedhole shape="pill_hole_with_rect_pad" pcbX={0} pcbY={15} holeWidth={1} holeHeight={3} rectPadWidth={5} rectPadHeight={4} pcbRotation={30} />
    <smtpad shape="rotated_rect" pcbX={-40} pcbY={2} width={4} height={2} ccwRotation={30} />
    <smtpad shape="pill" pcbX={-30} pcbY={2} width={4} height={2} radius={1} />
    <smtpad shape="rotated_pill" pcbX={-20} pcbY={2} width={4} height={2} radius={1} ccwRotation={45} />
    <platedhole shape="hole_with_polygon_pad" pcbX={-40} pcbY={-12} holeShape="circle" holeDiameter={1} holeOffsetX={0.5} holeOffsetY={0} padOutline={[{x:-2,y:-2},{x:2,y:-2},{x:2,y:2},{x:-2,y:2}]} />
    <smtpad shape="polygon" points={[{x:-12,y:0},{x:-8,y:0},{x:-10,y:4}]} />
    <silkscreenrect pcbX={15} pcbY={28} width={6} height={4} filled stroke="none" />
    <silkscreenrect pcbX={25} pcbY={28} width={6} height={4} cornerRadius={1} strokeWidth={0.2} />
    <silkscreencircle pcbX={35} pcbY={28} radius={2} isFilled />
    <silkscreenpath route={[{x:10,y:16},{x:14,y:20},{x:18,y:16}]} strokeWidth={0.3} />
    <silkscreentext pcbX={20} pcbY={10} text="ANCHOR" anchorAlignment="top_left" pcbRotation={30} fontSize={2} />
    <silkscreentext pcbX={35} pcbY={10} text="BOTTOM" anchorAlignment="bottom_right" pcbRotation={45} fontSize={2} layer="bottom" />
    <pcbtrace route={[{route_type:"wire",x:10,y:0,width:0.4,layer:"top"},{route_type:"wire",x:20,y:0,width:0.4,layer:"top"},{route_type:"via",x:20,y:0,from_layer:"top",to_layer:"bottom",hole_diameter:0.7,outer_diameter:1.3},{route_type:"wire",x:20,y:0,width:0.4,layer:"bottom"},{route_type:"wire",x:30,y:0,width:0.4,layer:"bottom"}]} />
    <via pcbX={35} pcbY={0} holeDiameter={0.5} outerDiameter={1} fromLayer="top" toLayer="bottom" />
    <net name="GND" />
    <copperpour layer="inner1" connectsTo="net.GND" outline={[{x:5,y:-25},{x:25,y:-25},{x:25,y:-15},{x:5,y:-15}]} />
    <copperpour layer="top" connectsTo="net.GND" coveredWithSolderMask outline={[{x:28,y:-25},{x:43,y:-25},{x:43,y:-15},{x:28,y:-15}]} />
    {(["top_left", "top_center", "top_right", "center_left", "center", "center_right", "bottom_left", "bottom_center", "bottom_right"] as const).map((anchor, i) => (
      <silkscreentext key={anchor} pcbX={-35 + i * 9} pcbY={-33} text="Ab1" anchorAlignment={anchor} pcbRotation={i * 15} fontSize={1} />
    ))}
    <fabricationnoterect pcbX={5} pcbY={-10} width={4} height={2} />
    <fabricationnotepath route={[{x:10,y:-10},{x:15,y:-10},{x:15,y:-7}]} strokeWidth={0.2} />
    <courtyardrect pcbX={-30} pcbY={-15} width={8} height={6} />
    <courtyardcircle pcbX={-15} pcbY={-15} radius={3} />
    <fabricationnotetext pcbX={0} pcbY={-15} text="FAB" fontSize={2} />
  </board>
)

// Original CC0 test board made for Dutchman Electronics.
export default () => (
  <panel width={60} height={30}>
    <board width={20} height={20} pcbX={-15} pcbY={0} routingDisabled>
      <hole diameter={2} pcbX={0} pcbY={0} />
    </board>
    <board width={20} height={20} pcbX={15} pcbY={0} routingDisabled>
      <hole diameter={3} pcbX={0} pcbY={0} />
    </board>
  </panel>
)

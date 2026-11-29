import { Component } from './sub/component'
import { value } from '../outside'
export default () => <board width="20mm" height="10mm"><Component resistance={value} /></board>

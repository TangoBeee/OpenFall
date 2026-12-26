const test = require('node:test')
const assert = require('node:assert/strict')
const { readFileSync } = require('node:fs')
const { runInNewContext } = require('node:vm')
const source = readFileSync(__dirname + '/controls.js', 'utf8')

test('stable document ids, stale approval and field readback', () => {
    const origin = 'https://example.org'
    const field = {
        type: 'text', value: '', labels: [{innerText:'City'}],
        matches: selector => selector.startsWith('input:not') || selector === 'input,textarea',
        getAttribute: () => null, closest: () => null, checkVisibility: () => true,
        scrollIntoView() {}, getBoundingClientRect: () => ({x:1,y:1,width:50,height:20}),
        contains: el => el === field, isConnected:true, dispatchEvent() {}
    }
    const document = {
        querySelector: () => null, querySelectorAll: () => [field],
        getElementById: () => null, elementFromPoint: () => field
    }
    const window = {}
    const location = {origin,href:origin+'/'}
    const run = runInNewContext(source, {window,top:window,document,location,Event,
        crypto:require('node:crypto'),innerWidth:500,innerHeight:300,scrollX:0,scrollY:0})
    const [row] = run(origin,{op:'list'})
    const id = row.id
    assert.equal(row.label,'City')
    assert.equal(run(origin,{op:'list'})[0].id,id)
    const inspect = () => run(origin,{op:'inspect',id})
    const fill = () => run(origin,{op:'fill',id,value:'Paris'})
    assert.equal(inspect().clip.width,50)
    field.labels[0].innerText = 'Password'
    assert.equal(fill(),null)
    assert.equal(field.value,'')
    field.labels[0].innerText = 'City'
    inspect()
    assert.equal(fill(),true)
    assert.equal(field.value,'Paris')
    field.dispatchEvent = () => {field.value = ''}
    inspect()
    assert.equal(fill(),false)
    location.origin = 'https://elsewhere.org'
    assert.equal(inspect(),null)
})

(origin, {op, id, value}) => {
    if (location.origin !== origin || window !== top || document.querySelector('iframe,frame,embed,object')) return null
    const ids = globalThis.ids instanceof WeakMap ? globalThis.ids : (globalThis.ids = new WeakMap())
    const text = s => String(s || '').trim().replace(/\s+/g, ' ')
    const controls = document.querySelectorAll('form,input,textarea,select,button,a[href],[role="button"],[role="link"]')
    const rows = []
    for (const el of controls) {
        if (!el.checkVisibility({checkOpacity:true, checkVisibilityCSS:true}) || el.type === 'hidden') continue
        if (!ids.has(el)) ids.set(el, crypto.randomUUID())
        const key = ids.get(el)
        if (op !== 'list' && id !== key) continue
        const form = el.matches('form')
        const toggle = el.matches('input[type=checkbox],input[type=radio]')
        const role = form ? 'form' : el.matches('select') ? 'select' : toggle ? el.type :
            el.matches('input:not([type=submit],[type=button],[type=reset],[type=image]),textarea') ? 'field' :
            el.matches('a,[role=link]') ? 'link' :
            el.matches('button,[role=button],input[type=submit],input[type=button],input[type=reset],input[type=image]') ? 'button' : 'field'
        const labelled = (el.getAttribute('aria-labelledby') || '').split(/\s+/).map(k=>document.getElementById(k)?.innerText).join(' ')
        const labels = Array.from(el.labels || [], l=>l.innerText).join(' ')
        const label = text(el.getAttribute('aria-label') || text(labelled) || labels || el.placeholder || el.title ||
            (form ? el.name : el.innerText) || (role === 'button' && el.value) || el.name || el.id)
        const group = text(el.closest('fieldset')?.querySelector('legend')?.innerText || el.form?.getAttribute('aria-label'))
        const metadata = f => [f.type,f.name,f.id,f.autocomplete,f.placeholder,f.title,
            f.getAttribute('aria-label'),...Array.from(f.labels || [], l=>l.innerText)].join(' ')
        const hints = [metadata(el),labelled].join(' ')
        const options = role === 'select' ? Array.from(el.options,o=>({label:o.label,value:o.value})) : undefined
        const row = {id:key,role,label,group,hints,options}
        if (op === 'list') {
            row.preview = toggle ? el.checked : role === 'field' || options ?
                (el.type === 'password' || el.type === 'file' ? '' : el.value.slice(0,60)) : ''
            rows.push(row)
            continue
        }
        if (el.matches(':disabled,[aria-disabled=true]') || el.readOnly || el.type === 'file') return null
        if (op === 'inspect') el.scrollIntoView({block:'center',behavior:'instant'})
        const {x,y,width,height} = el.getBoundingClientRect()
        const left = Math.max(0,x), topEdge = Math.max(0,y)
        const w = Math.min(innerWidth,x+width)-left, h = Math.min(innerHeight,y+height)-topEdge
        if (w<=0 || h<=0 || !el.contains(document.elementFromPoint(left+w/2,topEdge+h/2))) return null
        const clip = {x:left+scrollX,y:topEdge+scrollY,width:w,height:h,scale:1}
        const owner = form ? el : el.form
        const fields = owner && Array.from(owner.elements, f=>[metadata(f),f.value,f.checked])
        if (fields && (form || el.type === 'submit' || el.type === 'image')) {
            row.hints += ' ' + fields.map(f=>f[0]).join(' ')
        }
        const target = {row,clip,url:location.href,href:el.href,fields,action:owner?.action,override:el.formAction,
            state:toggle ? el.checked : el.value,content:form ? el.innerText : undefined}
        if (op === 'inspect') {
            globalThis.pending = JSON.stringify(target)
            return {row,clip}
        }
        // Compare in the same isolated-world task as the mutation.
        if (globalThis.pending !== JSON.stringify(target)) return null
        globalThis.pending = null
        if (op === 'click' && ['link','button'].includes(role)) {
            if (el.href && new URL(el.href).origin !== origin) return null
            el.click()
        }
        else if (op === 'submit' && form) HTMLFormElement.prototype.requestSubmit.call(el)
        else if (op === 'check' && toggle && typeof value === 'boolean') {
            if (el.checked !== value) el.click()
            return el.isConnected && el.checked === value
        } else if (typeof value === 'string' && (
            (op === 'fill' && role === 'field' && el.matches('input,textarea')) ||
            (op === 'select' && options?.some((o,i)=>o.value === value && !el.options[i].matches(':disabled'))))) {
            el.value = value
            el.dispatchEvent(new Event('input',{bubbles:true}))
            el.dispatchEvent(new Event('change',{bubbles:true}))
            return el.isConnected && el.value === value
        } else return null
        return true
    }
    return op === 'list' ? rows : null
}

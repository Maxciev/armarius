// Armarius: only WebKit needs `allow-scripts` (see where the sandbox is set); everywhere
// else the frame of a book runs no script at all
const SANDBOX = /AppleWebKit/.test(navigator.userAgent) && !/Chrome|Chromium|Edg\//.test(navigator.userAgent)
    ? 'allow-same-origin allow-scripts' : 'allow-same-origin'

const parseViewport = str => str
    ?.split(/[,;\s]/) // NOTE: technically, only the comma is valid
    ?.filter(x => x)
    ?.map(x => x.split('=').map(x => x.trim()))

const getViewport = (doc, viewport) => {
    // use `viewBox` for SVG
    if (doc.documentElement.localName === 'svg') {
        const [, , width, height] = doc.documentElement
            .getAttribute('viewBox')?.split(/\s/) ?? []
        return { width, height }
    }

    // get `viewport` `meta` element
    const meta = parseViewport(doc.querySelector('meta[name="viewport"]')
        ?.getAttribute('content'))
    if (meta) return Object.fromEntries(meta)

    // fallback to book's viewport
    if (typeof viewport === 'string') return parseViewport(viewport)
    if (viewport?.width && viewport.height) return viewport

    // if no viewport (possibly with image directly in spine), get image size
    const img = doc.querySelector('img')
    if (img) return { width: img.naturalWidth, height: img.naturalHeight }

    // just show *something*, i guess...
    console.warn(new Error('Missing viewport properties'))
    return { width: 1000, height: 2000 }
}

// Armarius: how the pages are shown is chosen by the reader, by attributes:
// `spread`: "none" (one page), "both" (two), "auto" (two in a window wider than high); without it,
//   as the book says;
// `direction`: "ltr" or "rtl"; without it, the book's;
// `zoom`: "fit-page" (as without it), "fit-width", or how many times larger than fitted to the page.
// A page larger than the view is moved in it: by the web view (the wheel, a finger), and by `next`,
// `prev` and `aside`.
const ASIDE = 80

export class FixedLayout extends HTMLElement {
    static observedAttributes = ['zoom', 'spread', 'direction']
    #root = this.attachShadow({ mode: 'closed' })
    #observer = new ResizeObserver(() => this.#resized())
    // Armarius: which page each frame shows
    #indexes = new WeakMap()
    #spreads
    #index = -1
    defaultViewport
    spread
    #portrait = false
    #left
    #right
    #center
    #side
    #zoom
    // Armarius: the pages being turned to, the last asked alone
    #turning = 0
    #leave
    constructor() {
        super()

        const sheet = new CSSStyleSheet()
        this.#root.adoptedStyleSheets = [sheet]
        sheet.replaceSync(`:host {
            width: 100%;
            height: 100%;
            display: flex;
            /* Armarius: the margins of the pages put them in the middle: "center"
               here has WebKit count the places of a larger page from its middle */
            justify-content: flex-start;
            align-items: center;
            overflow: auto;
            /* Armarius: the left page is on the left in a window written from right to left too */
            direction: ltr;
        }`)

        this.#observer.observe(this)
    }
    attributeChangedCallback(name, _, value) {
        switch (name) {
            case 'zoom':
                this.#zoom = value !== 'fit-width' && value !== 'fit-page'
                    ? parseFloat(value) : value
                this.#render()
                // Armarius: a page made as wide as the view is read from its top
                if (value === 'fit-width') this.#show(1)
                break
            // Armarius: the pages are paired again, and the one shown stays
            case 'spread':
            case 'direction':
                if (this.book && value !== _) this.#pairAgain()
                break
        }
    }
    async #createFrame({ index, src: srcOption }) {
        const srcOptionIsString = typeof srcOption === 'string'
        const src = srcOptionIsString ? srcOption : srcOption?.src
        const onZoom = srcOptionIsString ? null : srcOption?.onZoom
        const element = document.createElement('div')
        element.setAttribute('dir', 'ltr')
        const iframe = document.createElement('iframe')
        // Armarius: the page it shows, for `getContents`
        this.#indexes.set(iframe, index)
        element.append(iframe)
        Object.assign(iframe.style, {
            border: '0',
            display: 'none',
            overflow: 'hidden',
        })
        // `allow-scripts` is needed for events because of WebKit bug
        // https://bugs.webkit.org/show_bug.cgi?id=218086
        iframe.setAttribute('sandbox', SANDBOX)
        iframe.setAttribute('scrolling', 'no')
        iframe.setAttribute('part', 'filter')
        this.#root.append(element)
        if (!src) return { blank: true, element, iframe }
        return new Promise(resolve => {
            // Armarius: taken away before it is there, it is not waited for
            this.#leave = () => resolve(null)
            iframe.addEventListener('load', () => {
                const doc = iframe.contentDocument
                this.dispatchEvent(new CustomEvent('load', { detail: { doc, index } }))
                const { width, height } = getViewport(doc, this.defaultViewport)
                resolve({
                    element, iframe,
                    width: parseFloat(width),
                    height: parseFloat(height),
                    onZoom,
                })
            }, { once: true })
            iframe.src = src
        })
    }
    #render(side = this.#side) {
        if (!side) return
        const left = this.#left ?? {}
        const right = this.#center ?? this.#right ?? {}
        const target = side === 'left' ? left : right
        // Armarius: a page moved in the view stays where it is there; nothing is hidden behind the
        // bar that moves a page as wide as the view
        const at = this.#middle()
        this.style.overflowY = ''
        let { width, height } = this.getBoundingClientRect()
        const portrait = this.spread !== 'both' && this.spread !== 'portrait'
            && height > width
        this.#portrait = portrait
        const blankWidth = left.width ?? right.width ?? 0
        const blankHeight = left.height ?? right.height ?? 0

        // Armarius: a number is so many times the size fitted to the page
        const scaleOf = zoom => (zoom === 'fit-width'
                ? (portrait || this.#center
                    ? width / (target.width ?? blankWidth)
                    : width / ((left.width ?? blankWidth) + (right.width ?? blankWidth)))
                : (portrait || this.#center
                    ? Math.min(
                        width / (target.width ?? blankWidth),
                        height / (target.height ?? blankHeight))
                    : Math.min(
                        width / ((left.width ?? blankWidth) + (right.width ?? blankWidth)),
                        height / Math.max(
                            left.height ?? blankHeight,
                            right.height ?? blankHeight)))
            ) || 1
        const fitted = scaleOf('fit-page')
        const times = typeof this.#zoom === 'number' && this.#zoom > 0 ? this.#zoom : 1
        let scale = this.#zoom === 'fit-width' ? scaleOf('fit-width') : fitted * times
        const highest = portrait || this.#center ? target.height ?? blankHeight
            : Math.max(left.height ?? blankHeight, right.height ?? blankHeight)
        if (this.#zoom === 'fit-width' && highest * scale > height + 1) {
            this.style.overflowY = 'scroll'
            width = this.clientWidth || width
            scale = scaleOf('fit-width')
        }
        this.#times = scale / fitted

        const transform = frame => {
            let { element, iframe, width, height, blank, onZoom } = frame
            if (!iframe) return
            if (onZoom) onZoom({ doc: frame.iframe.contentDocument, scale })
            const iframeScale = onZoom ? scale : 1
            Object.assign(iframe.style, {
                width: `${width * iframeScale}px`,
                height: `${height * iframeScale}px`,
                transform: onZoom ? 'none' : `scale(${scale})`,
                transformOrigin: 'top left',
                display: blank ? 'none' : 'block',
            })
            Object.assign(element.style, {
                width: `${(width ?? blankWidth) * scale}px`,
                height: `${(height ?? blankHeight) * scale}px`,
                overflow: 'hidden',
                display: 'block',
                flexShrink: '0',
                marginBlock: 'auto',
                // Armarius: in the middle of the view, and reached whole when it is larger
                marginLeft: frame === this.#right && !portrait ? '0' : 'auto',
                marginRight: frame === this.#left && !portrait ? '0' : 'auto',
            })
            if (portrait && frame !== target) {
                element.style.display = 'none'
            }
        }
        if (this.#center) {
            transform(this.#center)
        } else {
            transform(left)
            transform(right)
        }
        this.#moveTo(at)
    }
    // Armarius: how much larger the pages are than fitted to the page
    #times = 1
    get times() {
        return this.#times
    }
    // Armarius: what is in the middle of the view, as parts of what there is to see
    #middle() {
        const { scrollLeft, scrollTop, clientWidth, clientHeight, scrollWidth, scrollHeight } = this
        return [
            scrollWidth > clientWidth ? (scrollLeft + clientWidth / 2) / scrollWidth : 0.5,
            scrollHeight > clientHeight ? (scrollTop + clientHeight / 2) / scrollHeight : 0.5,
        ]
    }
    #moveTo([x, y]) {
        this.scrollLeft = x * this.scrollWidth - this.clientWidth / 2
        this.scrollTop = y * this.scrollHeight - this.clientHeight / 2
    }
    // Armarius: the beginning (1) or the end (-1) of what is shown, a page larger than the view
    #show(by) {
        const { first, last } = this.#shown() ?? {}
        const { element } = (by > 0 ? first : last) ?? {}
        if (!element) return
        const box = element.getBoundingClientRect()
        const view = this.getBoundingClientRect()
        const toLeft = by > 0 ? !this.rtl : this.rtl
        this.scrollLeft += toLeft ? box.left - view.left : box.right - view.left - this.clientWidth
        this.scrollTop = by > 0 ? 0 : this.scrollHeight
    }
    // Armarius: the pages that show, the first and the last as they are read
    #shown() {
        if (this.#center) return { first: this.#center, last: this.#center }
        const [first, last] = this.rtl ? [this.#right, this.#left] : [this.#left, this.#right]
        if (!first || !last) return
        if (this.#portrait) {
            const one = this.#side === 'left' ? this.#left : this.#right
            return { first: one, last: one }
        }
        return { first: first.blank ? last : first, last: last.blank ? first : last }
    }
    // Armarius: the view changed its size: one page may show where two did
    #resized() {
        const before = this.#portrait
        this.#render()
        if (!this.#side || this.#portrait === before) return
        const { left, right } = this.#spreads[this.#index] ?? {}
        if (!left || !right) return
        if (this.#portrait) {
            this.#side = this.rtl ? 'right' : 'left'
            this.#render()
        }
        this.#reportLocation('layout')
    }
    // Armarius: a page larger than the view, for what moves it (as a chapter scrolled: `paginator.js`)
    get scrolled() {
        return this.scrollHeight > this.clientHeight + 1 || this.scrollWidth > this.clientWidth + 1
    }
    get size() {
        return this.scrolled ? this.clientHeight : undefined
    }
    get start() {
        return this.scrollTop
    }
    get end() {
        return this.scrollTop + this.clientHeight
    }
    get viewSize() {
        return this.scrollHeight
    }
    // Armarius: moves the page to show more of its left or of its right; false when there is no more
    aside(to) {
        const before = this.scrollLeft
        this.scrollLeft += to === 'left' ? -ASIDE : ASIDE
        return Math.abs(this.scrollLeft - before) >= 1
    }
    async #showSpread({ left, right, center, side }) {
        const turning = this.#turning
        this.#root.replaceChildren()
        this.#leave?.()
        this.#left = null
        this.#right = null
        this.#center = null
        if (center) {
            const frame = await this.#createFrame(center)
            // Armarius: other pages were asked since
            if (turning !== this.#turning) return
            this.#center = frame
            this.#side = 'center'
            this.#render()
        } else {
            const frameL = await this.#createFrame(left)
            if (turning !== this.#turning) return
            const frameR = await this.#createFrame(right)
            if (turning !== this.#turning) return
            this.#left = frameL
            this.#right = frameR
            this.#side = this.#left.blank ? 'right'
                : this.#right.blank ? 'left' : side
            this.#render()
        }
    }
    #goLeft() {
        if (this.#center || this.#left?.blank) return
        if (this.#portrait && this.#left?.element?.style?.display === 'none') {
            this.#side = 'left'
            this.#render()
            this.#reportLocation('page')
            return true
        }
    }
    #goRight() {
        if (this.#center || this.#right?.blank) return
        if (this.#portrait && this.#right?.element?.style?.display === 'none') {
            this.#side = 'right'
            this.#render()
            this.#reportLocation('page')
            return true
        }
    }
    open(book) {
        this.book = book
        this.defaultViewport = book.rendition?.viewport
        this.#pair()
    }
    // Armarius: the pages paired in another way, at the page shown
    #pairAgain() {
        const shown = this.#index < 0 ? null : this.book.sections[this.index]
        this.#pair()
        if (!shown) return
        this.#index = -1
        const { index, side } = this.getSpreadOf(shown)
        this.goToSpread(index, side, 'layout').catch(e => console.error(e))
    }
    // Armarius: apart from `open`, for the choices of the reader (`spread`, `direction`)
    #pair() {
        const { book } = this
        this.spread = this.getAttribute('spread') ?? book.rendition?.spread
        const rtl = (this.getAttribute('direction') ?? book.dir) === 'rtl'
        const ltr = !rtl
        this.rtl = rtl
        // (the sides a book gives its pages are those of its own direction)
        const turned = rtl !== (book.dir === 'rtl')

        // (a part of a Kindle file that holds nothing is no page)
        const sections = book.sections.filter(({ load }) => load)

        if (this.spread === 'none')
            this.#spreads = sections.map(section => ({ center: section }))
        else this.#spreads = sections.reduce((arr, section, i) => {
            const last = arr[arr.length - 1]
            const pageSpread = turned && section.pageSpread !== 'center'
                ? undefined : section.pageSpread
            const newSpread = () => {
                const spread = {}
                arr.push(spread)
                return spread
            }
            if (pageSpread === 'center') {
                const spread = last.left || last.right ? newSpread() : last
                spread.center = section
            }
            else if (pageSpread === 'left') {
                const spread = last.center || last.left || ltr && i ? newSpread() : last
                spread.left = section
            }
            else if (pageSpread === 'right') {
                const spread = last.center || last.right || rtl && i ? newSpread() : last
                spread.right = section
            }
            else if (ltr) {
                if (last.center || last.right) newSpread().left = section
                else if (last.left || !i) last.right = section
                else last.left = section
            }
            else {
                if (last.center || last.left) newSpread().right = section
                else if (last.right || !i) last.left = section
                else last.right = section
            }
            return arr
        }, [{}])
    }
    // Armarius: of two pages shown, the one read first; `last`, the other
    get index() {
        const { left, right, center } = this.#spreads[this.#index]
        const [first, last] = this.rtl ? [right, left] : [left, right]
        const section = center ?? (this.#portrait
            ? this.#side === 'left' ? left ?? right : right ?? left
            : first ?? last)
        return this.book.sections.indexOf(section)
    }
    get last() {
        const { left, right, center } = this.#spreads[this.#index]
        const last = this.rtl ? left : right
        return center || this.#portrait || !last ? this.index
            : this.book.sections.indexOf(last)
    }
    #reportLocation(reason) {
        this.dispatchEvent(new CustomEvent('relocate', { detail:
            { reason, range: null, index: this.index, last: this.last, fraction: 0, size: 1 } }))
    }
    getSpreadOf(section) {
        const spreads = this.#spreads
        for (let index = 0; index < spreads.length; index++) {
            const { left, right, center } = spreads[index]
            if (left === section) return { index, side: 'left' }
            if (right === section) return { index, side: 'right' }
            if (center === section) return { index, side: 'center' }
        }
    }
    async goToSpread(index, side, reason, back) {
        if (index < 0 || index > this.#spreads.length - 1) return
        if (index === this.#index) {
            // Armarius: the other of two pages shown one at a time: it is the one shown from now on
            if (!this.#portrait || !side || side === this.#side) return
            this.#side = side
            this.#render()
            this.#show(1)
            this.#reportLocation(reason)
            return
        }
        this.#index = index
        // Armarius: pages asked for before those are there leave them their place
        const turning = ++this.#turning
        const spread = this.#spreads[index]
        if (spread.center) {
            const index = this.book.sections.indexOf(spread.center)
            const src = await spread.center?.load?.()
            if (turning !== this.#turning) return
            await this.#showSpread({ center: { index, src } })
        } else {
            const indexL = this.book.sections.indexOf(spread.left)
            const indexR = this.book.sections.indexOf(spread.right)
            const srcL = await spread.left?.load?.()
            const srcR = await spread.right?.load?.()
            if (turning !== this.#turning) return
            const left = { index: indexL, src: srcL }
            const right = { index: indexR, src: srcR }
            await this.#showSpread({ left, right, side })
        }
        if (turning !== this.#turning) return
        this.#show(back ? -1 : 1)
        this.#reportLocation(reason)
    }
    async select(target) {
        await this.goTo(target)
        // TODO
    }
    async goTo(target) {
        const { book } = this
        const resolved = await target
        const section = book.sections[resolved.index]
        if (!section) return
        const { index, side } = this.getSpreadOf(section) ?? {}
        if (index !== undefined) await this.goToSpread(index, side)
    }
    // Armarius: `distance`: a page larger than the view is moved by so much first, to its end
    async next(distance) {
        if (distance && this.viewSize - this.end > 2) return this.#scroll(distance)
        const s = this.rtl ? this.#goLeft() : this.#goRight()
        if (s) this.#show(1)
        if (!s) return this.goToSpread(this.#index + 1, this.rtl ? 'right' : 'left', 'page')
    }
    async prev(distance) {
        if (distance && this.start > 0) return this.#scroll(-distance)
        const s = this.rtl ? this.#goRight() : this.#goLeft()
        if (s) this.#show(distance ? -1 : 1)
        // Armarius: gone back to by moving up a page, one is shown from its foot
        if (!s) return this.goToSpread(this.#index - 1, this.rtl ? 'left' : 'right', 'page', !!distance)
    }
    #scroll(by) {
        this.scrollTop += by
    }
    getContents() {
        return Array.from(this.#root.querySelectorAll('iframe'), frame => ({
            doc: frame.contentDocument,
            // Armarius: the page's number
            index: this.#indexes.get(frame),
            // TODO: overlayer
        }))
    }
    destroy() {
        this.#observer.unobserve(this)
    }
}

customElements.define('foliate-fxl', FixedLayout)

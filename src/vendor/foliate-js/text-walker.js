const walkRange = (range, walker) => {
    const nodes = []
    for (let node = walker.currentNode; node; node = walker.nextNode()) {
        const compare = range.comparePoint(node, 0)
        if (compare === 0) nodes.push(node)
        else if (compare > 0) break
    }
    return nodes
}

const walkDocument = (_, walker) => {
    const nodes = []
    for (let node = walker.nextNode(); node; node = walker.nextNode())
        nodes.push(node)
    return nodes
}

const filter = NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT
    | NodeFilter.SHOW_CDATA_SECTION

const acceptNode = node => {
    if (node.nodeType === 1) {
        const name = node.tagName.toLowerCase()
        if (name === 'script' || name === 'style') return NodeFilter.FILTER_REJECT
        return NodeFilter.FILTER_SKIP
    }
    return NodeFilter.FILTER_ACCEPT
}

// Armarius: two pieces of text are apart when they are not in the same paragraph, title, cell…, or
// when a line ends between them (the same marks as `plain` in `bookfile.rs`, which reads the words
// of the index)
const BLOCK = 'p, div, h1, h2, h3, h4, h5, h6, li, dt, dd, td, th, blockquote, pre, figcaption, caption, section, article, aside, body, '
    + 'address, center, details, fieldset, figure, footer, form, header, legend, main, nav, summary, table, ul, ol, dl'
const blockOf = node => node.parentElement?.closest(BLOCK) ?? null
const LINE_ENDS = ['br', 'hr']
const lineEndsBetween = (root, before, after) => {
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT)
    walker.currentNode = before
    for (let node = walker.nextNode(); node && node !== after; node = walker.nextNode())
        if (node.nodeType === 1 && LINE_ENDS.includes(node.localName.toLowerCase())) return true
    return false
}

export const textWalker = function* (x, func, filterFunc) {
    const root = x.commonAncestorContainer ?? x.body ?? x
    const walker = document.createTreeWalker(root, filter, { acceptNode: filterFunc || acceptNode })
    const walk = x.commonAncestorContainer ? walkRange : walkDocument
    const nodes = walk(x, walker)
    const strs = nodes.map(node => node.nodeValue ?? '')
    // Armarius: whether a piece begins another paragraph, or another line, than the one before it
    strs.apart = i => blockOf(nodes[i]) !== blockOf(nodes[i - 1]) || lineEndsBetween(root, nodes[i - 1], nodes[i])
    const makeRange = (startIndex, startOffset, endIndex, endOffset) => {
        const range = document.createRange()
        range.setStart(nodes[startIndex], startOffset)
        range.setEnd(nodes[endIndex], endOffset)
        return range
    }
    for (const match of func(strs, makeRange)) yield match
}

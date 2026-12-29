// Armarius's own: the text of a PDF's page as a document, for the engine's search.
//
// It is laid as the page is shown (`renderPage` in `pdf.js`, and the text layer of pdf.js: a `span`
// for each piece of text that is not empty, a `br` at the end of a line), so that a place found in
// it is the same place in the page: the two have the same CFI. No page is drawn for it.

/** @param {{ str?: string, hasEOL?: boolean }[]} items what `getTextContent` answers */
export const textDocument = items => {
    const doc = document.implementation.createHTMLDocument('')
    const [canvas, text] = ['canvas', 'textLayer'].map(name => {
        const div = doc.createElement('div')
        div.className = name
        doc.body.append(div)
        return div
    })
    canvas.className = ''
    canvas.id = 'canvas'
    for (const { str, hasEOL } of items) {
        if (str === undefined) continue
        if (str) {
            const span = doc.createElement('span')
            span.textContent = str
            text.append(span)
        }
        // (a space for the search, between the last word of a line and the first of the next: a
        // piece of text between two elements changes the CFI of none)
        if (hasEOL) text.append('\n', doc.createElement('br'))
    }
    return doc
}

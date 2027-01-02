// Armarius: foliate-js's `pdf.js` (same commit as the rest), with pdf.js taken from the
// `pdfjs-dist` package instead of a copy in `vendor/pdfjs/`: the worker is bundled by Vite, the
// character maps, standard fonts and decoders (`cmaps/`, `standard_fonts/`, `wasm/`) are served
// at `/pdfjs/` (see `vite.config.ts`). Only the two style sheets are kept in `vendor/pdfjs/`. A
// page is drawn on a canvas, then shown as a picture: the frame of a page runs no script.
// Changes are marked `Armarius:`.

// Armarius: the package rather than a global set by a side-effect import
import * as pdfjsLib from 'pdfjs-dist'
import workerSrc from 'pdfjs-dist/build/pdf.worker.min.mjs?url'
// https://raw.githubusercontent.com/mozilla/pdf.js/refs/tags/v5.5.207/web/text_layer_builder.css
import textLayerBuilderCSS from './vendor/pdfjs/text_layer_builder.css?raw'
// https://raw.githubusercontent.com/mozilla/pdf.js/refs/tags/v5.5.207/web/annotation_layer_builder.css
import annotationLayerBuilderCSS from './vendor/pdfjs/annotation_layer_builder.css?raw'
// Armarius: a page's text, to search in it
import { textDocument } from './pdf-text.js'

const pdfjsPath = path => new URL(`/pdfjs/${path}`, location.href).toString()
pdfjsLib.GlobalWorkerOptions.workerSrc = workerSrc

// Armarius: the most a page is drawn at, in points: made larger still, its picture is stretched
const MOST_POINTS = 32e6
// Armarius: a size asked so soon after another is one of many (two fingers spread on a touchpad ask
// some sixty a second): the page is stretched to each, and drawn once no other comes, in milliseconds
const MANY = 150
// Armarius: the size each page is drawn at, or being drawn at, and what stops that
const drawings = new WeakMap()

const render = async (page, doc, zoom) => {
    const paper = page.getViewport({ scale: zoom })
    const ratio = Math.min(devicePixelRatio, Math.sqrt(MOST_POINTS / (paper.width * paper.height)))
    const scale = zoom * ratio
    // Armarius: at the size it has already there is nothing to draw; at another, the last asked is
    // the only one drawn (the wheel asks several in a row), and until it is there the page before is
    // stretched to it
    const before = drawings.get(doc)
    if (before?.scale === scale && before.ratio === ratio) return
    before?.task?.cancel()
    before?.text?.cancel()
    const drawing = { scale, ratio, asked: performance.now() }
    drawings.set(doc, drawing)
    const over = () => drawings.get(doc) !== drawing || !doc.defaultView
    doc.documentElement.style.transform = `scale(${1 / ratio})`
    doc.documentElement.style.transformOrigin = 'top left'
    doc.documentElement.style.setProperty('--scale-factor', scale)
    const viewport = page.getViewport({ scale })
    for (const old of doc.querySelectorAll('#canvas img'))
        Object.assign(old.style, { width: `${viewport.width}px`, height: `${viewport.height}px` })
    if (before && drawing.asked - before.asked < MANY) {
        await new Promise(resolve => setTimeout(resolve, MANY))
        if (over()) return
    }

    // the canvas must be in the `PDFDocument`'s `ownerDocument`
    // (`globalThis.document` by default); that's where the fonts are loaded
    const canvas = document.createElement('canvas')
    canvas.height = viewport.height
    canvas.width = viewport.width
    const canvasContext = canvas.getContext('2d')
    drawing.task = page.render({ canvasContext, viewport })
    try {
        await drawing.task.promise
    } catch (e) {
        canvas.width = canvas.height = 0
        if (over()) return
        drawings.delete(doc)
        throw e
    }
    // Armarius: the frame runs no script, and a canvas in a document without scripts shows only
    // what it holds inside (nothing): the page drawn is shown as a picture instead
    const blob = await new Promise(resolve => canvas.toBlob(resolve))
    canvas.width = canvas.height = 0
    // (the page may have been closed while it was drawn)
    if (!blob || over()) return
    const img = doc.createElement('img')
    img.alt = ''
    img.draggable = false
    img.src = URL.createObjectURL(blob)
    Object.assign(img.style, { display: 'block', width: `${viewport.width}px`, height: `${viewport.height}px` })
    const holder = doc.querySelector('#canvas')
    for (const old of holder.querySelectorAll('img')) URL.revokeObjectURL(old.src)
    holder.replaceChildren(img)

    const container = doc.querySelector('.textLayer')
    const textContentSource = await page.streamTextContent()
    if (over()) return
    // Armarius: drawn again at each zoom, the layers are emptied first
    container.replaceChildren()
    const textLayer = new pdfjsLib.TextLayer({ textContentSource, container, viewport })
    // (stopped by the drawing of another size, which empties the layer: its words are not mixed
    // with the new ones)
    drawing.text = textLayer
    try {
        await textLayer.render()
    } catch (e) {
        if (over()) return
        throw e
    }
    if (over()) return
    // Armarius: the text is there, or there again at another size: what marks it marks it again
    doc.dispatchEvent(new Event('text-layer'))

    // hide "offscreen" canvases appended to docuemnt when rendering text layer
    // https://github.com/mozilla/pdf.js/blob/642b9a5ae67ef642b9a8808fd9efd447e8c350e2/web/pdf_viewer.css#L51-L58
    for (const canvas of document.querySelectorAll('.hiddenCanvasElement'))
        Object.assign(canvas.style, {
            position: 'absolute',
            top: '0',
            left: '0',
            width: '0',
            height: '0',
            display: 'none',
        })

    // fix text selection
    // https://github.com/mozilla/pdf.js/blob/642b9a5ae67ef642b9a8808fd9efd447e8c350e2/web/text_layer_builder.js#L105-L107
    const endOfContent = document.createElement('div')
    endOfContent.className = 'endOfContent'
    container.append(endOfContent)
    // TODO: this only works in Firefox; see https://github.com/mozilla/pdf.js/pull/17923
    container.onpointerdown = () => container.classList.add('selecting')
    container.onpointerup = () => container.classList.remove('selecting')

    const annotations = await page.getAnnotations()
    if (over()) return
    const div = doc.querySelector('.annotationLayer')
    div.replaceChildren()
    const linkService = {
        goToDestination: () => {},
        getDestinationHash: dest => JSON.stringify(dest),
        // Armarius: only addresses on the web; anything else (`javascript:`, a file) is no link
        addLinkAttributes: (link, url) => {
            if (/^https?:/i.test(url)) link.href = url
        },
    }
    await new pdfjsLib.AnnotationLayer({ page, viewport, div, linkService })
        .render({ annotations })
}

const renderPage = async (page, getImageBlob) => {
    const viewport = page.getViewport({ scale: 1 })
    if (getImageBlob) {
        const canvas = document.createElement('canvas')
        canvas.height = viewport.height
        canvas.width = viewport.width
        const canvasContext = canvas.getContext('2d')
        await page.render({ canvasContext, viewport }).promise
        return new Promise(resolve => canvas.toBlob(resolve))
    }
    const src = URL.createObjectURL(new Blob([`
        <!DOCTYPE html>
        <html lang="en">
        <meta charset="utf-8">
        <meta name="viewport" content="width=${viewport.width}, height=${viewport.height}">
        <style>
        html, body {
            margin: 0;
            padding: 0;
        }
        /*
        https://github.com/mozilla/pdf.js/commit/bd05b255fabfc313b194bfe9a17ccded4d90fb5a
        */
        :root {
          --user-unit: 1;
          --total-scale-factor: calc(var(--scale-factor) * var(--user-unit));
          --scale-round-x: 1px;
          --scale-round-y: 1px;
        }
        ${textLayerBuilderCSS}
        ${annotationLayerBuilderCSS}
        </style>
        <div id="canvas"></div>
        <div class="textLayer"></div>
        <div class="annotationLayer"></div>
    `], { type: 'text/html' }))
    const onZoom = ({ doc, scale }) => render(page, doc, scale)
    return { src, onZoom }
}

const makeTOCItem = item => ({
    label: item.title,
    href: JSON.stringify(item.dest),
    subitems: item.items.length ? item.items.map(makeTOCItem) : null,
})

export const makePDF = async file => {
    const transport = new pdfjsLib.PDFDataRangeTransport(file.size, [])
    transport.requestDataRange = (begin, end) => {
        file.slice(begin, end).arrayBuffer().then(chunk => {
            transport.onDataRange(begin, chunk)
        })
    }
    const pdf = await pdfjsLib.getDocument({
        range: transport,
        cMapUrl: pdfjsPath('cmaps/'),
        standardFontDataUrl: pdfjsPath('standard_fonts/'),
        // Armarius: the decoders of JPEG 2000 and JBIG2 pictures (scans), and of colour profiles
        wasmUrl: pdfjsPath('wasm/'),
        isEvalSupported: false,
        // Armarius: a PDF's own scripts and forms are never run
        enableXfa: false,
    }).promise

    const book = { rendition: { layout: 'pre-paginated' } }

    const { metadata, info } = await pdf.getMetadata() ?? {}
    // TODO: for better results, parse `metadata.getRaw()`
    book.metadata = {
        title: metadata?.get('dc:title') ?? info?.Title,
        author: metadata?.get('dc:creator') ?? info?.Author,
        contributor: metadata?.get('dc:contributor'),
        description: metadata?.get('dc:description') ?? info?.Subject,
        language: metadata?.get('dc:language'),
        publisher: metadata?.get('dc:publisher'),
        subject: metadata?.get('dc:subject'),
        identifier: metadata?.get('dc:identifier'),
        source: metadata?.get('dc:source'),
        rights: metadata?.get('dc:rights'),
    }

    const outline = await pdf.getOutline()
    book.toc = outline?.map(makeTOCItem)

    const cache = new Map()
    book.sections = Array.from({ length: pdf.numPages }).map((_, i) => ({
        id: i,
        load: async () => {
            const cached = cache.get(i)
            if (cached) return cached
            const url = await renderPage(await pdf.getPage(i + 1))
            cache.set(i, url)
            return url
        },
        // Armarius: the page's text asked of pdf.js, without drawing the page
        createDocument: async () => textDocument((await (await pdf.getPage(i + 1)).getTextContent()).items),
        size: 1000,
    }))
    book.isExternal = uri => /^\w+:/i.test(uri)
    book.resolveHref = async href => {
        const parsed = JSON.parse(href)
        const dest = typeof parsed === 'string'
            ? await pdf.getDestination(parsed) : parsed
        const index = await pdf.getPageIndex(dest[0])
        return { index }
    }
    book.splitTOCHref = async href => {
        const parsed = JSON.parse(href)
        const dest = typeof parsed === 'string'
            ? await pdf.getDestination(parsed) : parsed
        const index = await pdf.getPageIndex(dest[0])
        return [index, null]
    }
    book.getTOCFragment = doc => doc.documentElement
    book.getCover = async () => renderPage(await pdf.getPage(1), true)
    // Armarius: the pages made are let go with the book
    book.destroy = () => {
        for (const { src } of cache.values()) URL.revokeObjectURL(src)
        cache.clear()
        pdf.destroy()
    }
    return book
}

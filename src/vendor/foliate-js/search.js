// length for context in excerpts
const CONTEXT_LENGTH = 50

const normalizeWhitespace = str => str.replace(/\s+/g, ' ')

// Armarius: a word typed on a keyboard is found as a book prints it (’ for ', “ for ")
const plainQuotes = str => str.replace(/[‘’ʼ′]/g, "'").replace(/[“”„″]/g, '"')

// Armarius: the text around what is found is taken from the pieces of text beside it too: a word
// in italics is a piece alone, and had no words around
const textBefore = (strs, index, offset) => {
    let text = strs[index].slice(0, offset)
    while (normalizeWhitespace(text).trimStart().length <= CONTEXT_LENGTH && index > 0) {
        text = (strs.apart?.(index) ? ' ' : '') + text
        text = strs[--index] + text
    }
    return text
}
const textAfter = (strs, index, offset) => {
    let text = strs[index].slice(offset)
    while (normalizeWhitespace(text).trimEnd().length <= CONTEXT_LENGTH && index < strs.length - 1) {
        text += strs.apart?.(index + 1) ? ' ' : ''
        text += strs[++index]
    }
    return text
}

const makeExcerpt = (strs, { startIndex, startOffset, endIndex, endOffset }) => {
    const start = strs[startIndex]
    const end = strs[endIndex]
    // Armarius: the pieces compared and cut by their number (two pieces of the same words were
    // taken for one, and those between them were left out)
    let match = start.slice(startOffset, startIndex === endIndex ? endOffset : undefined)
    for (let i = startIndex + 1; i <= endIndex; i++)
        match += (strs.apart?.(i) ? ' ' : '') + (i === endIndex ? end.slice(0, endOffset) : strs[i])
    const trimmedStart = normalizeWhitespace(textBefore(strs, startIndex, startOffset)).trimStart()
    const trimmedEnd = normalizeWhitespace(textAfter(strs, endIndex, endOffset)).trimEnd()
    const ellipsisPre = trimmedStart.length < CONTEXT_LENGTH ? '' : '…'
    const ellipsisPost = trimmedEnd.length < CONTEXT_LENGTH ? '' : '…'
    const pre = `${ellipsisPre}${trimmedStart.slice(-CONTEXT_LENGTH)}`
    const post = `${trimmedEnd.slice(0, CONTEXT_LENGTH)}${ellipsisPost}`
    return { pre, match, post }
}

const simpleSearch = function* (strs, query, options = {}) {
    const { locales = 'en', sensitivity } = options
    const matchCase = sensitivity === 'variant'
    const haystack = strs.join('')
    const lowerHaystack = matchCase ? haystack : haystack.toLocaleLowerCase(locales)
    const needle = matchCase ? query : query.toLocaleLowerCase(locales)
    const needleLength = needle.length
    let index = -1
    let strIndex = -1
    let sum = 0
    do {
        index = lowerHaystack.indexOf(needle, index + 1)
        if (index > -1) {
            while (sum <= index) sum += strs[++strIndex].length
            const startIndex = strIndex
            const startOffset = index - (sum - strs[strIndex].length)
            const end = index + needleLength
            while (sum <= end) sum += strs[++strIndex].length
            const endIndex = strIndex
            const endOffset = end - (sum - strs[strIndex].length)
            const range = { startIndex, startOffset, endIndex, endOffset }
            yield { range, excerpt: makeExcerpt(strs, range) }
        }
    } while (index > -1)
}

const segmenterSearch = function* (strs, query, options = {}) {
    query = plainQuotes(normalizeWhitespace(query))
    const { locales = 'en', granularity = 'word', sensitivity = 'base' } = options
    let segmenter, collator
    try {
        segmenter = new Intl.Segmenter(locales, { usage: 'search', granularity })
        collator = new Intl.Collator(locales, { sensitivity })
    } catch (e) {
        console.warn(e)
        segmenter = new Intl.Segmenter('en', { usage: 'search', granularity })
        collator = new Intl.Collator('en', { sensitivity })
    }
    const queryLength = Array.from(segmenter.segment(query)).length

    const substrArr = []
    let strIndex = 0
    let segments = segmenter.segment(strs[strIndex])[Symbol.iterator]()
    main: while (strIndex < strs.length) {
        while (substrArr.length < queryLength) {
            const { done, value } = segments.next()
            if (done) {
                // the current string is exhausted
                // move on to the next string
                strIndex++
                if (strIndex < strs.length) {
                    // Armarius: two words of two lines, or of two paragraphs, are not one word
                    if (strs.apart?.(strIndex) && !/\s/u.test(substrArr[substrArr.length - 1]?.segment))
                        substrArr.push({ strIndex, index: 0, segment: ' ' })
                    segments = segmenter.segment(strs[strIndex])[Symbol.iterator]()
                    continue
                } else break main
            }
            const { index, segment } = value
            // ignore formatting characters
            if (!/[^\p{Format}]/u.test(segment)) continue
            // normalize whitespace
            if (/\s/u.test(segment)) {
                if (!/\s/u.test(substrArr[substrArr.length - 1]?.segment))
                    substrArr.push({ strIndex, index, segment: ' ' })
                continue
            }
            value.strIndex = strIndex
            substrArr.push(value)
        }
        const substr = plainQuotes(substrArr.map(x => x.segment).join(''))
        if (collator.compare(query, substr) === 0) {
            const endIndex = strIndex
            const lastSeg = substrArr[substrArr.length - 1]
            const endOffset = lastSeg.index + lastSeg.segment.length
            const startIndex = substrArr[0].strIndex
            const startOffset = substrArr[0].index
            const range = { startIndex, startOffset, endIndex, endOffset }
            yield { range, excerpt: makeExcerpt(strs, range) }
        }
        substrArr.shift()
    }
}

// Armarius: whole words. The segmenter's words are kept for the languages that write them with no
// space between them; elsewhere a word is whole when no letter and no figure touches it: "été" is
// in "l’été", which is one word for the segmenter
const UNSPACED = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Thai}\p{Script=Lao}\p{Script=Khmer}\p{Script=Myanmar}]/u
const LETTER_BEFORE = /[\p{L}\p{N}\p{M}]$/u
const LETTER_AFTER = /^[\p{L}\p{N}\p{M}]/u
const wholeWords = function* (strs, results) {
    for (const result of results) {
        const { startIndex, startOffset, endIndex, endOffset } = result.range
        if (LETTER_BEFORE.test(strs[startIndex].slice(0, startOffset).slice(-2))) continue
        if (LETTER_AFTER.test(strs[endIndex].slice(endOffset, endOffset + 2))) continue
        yield result
    }
}

export const search = (strs, query, options) => {
    // Armarius: see `wholeWords`
    if (options.granularity === 'word' && !UNSPACED.test(query))
        return wholeWords(strs, search(strs, query, { ...options, granularity: 'grapheme' }))
    const { granularity = 'grapheme', sensitivity = 'base' } = options
    if (!Intl?.Segmenter || granularity === 'grapheme'
    && (sensitivity === 'variant' || sensitivity === 'accent'))
        return simpleSearch(strs, query, options)
    return segmenterSearch(strs, query, options)
}

export const searchMatcher = (textWalker, opts) => {
    const { defaultLocale, matchCase, matchDiacritics, matchWholeWords, acceptNode } = opts
    return function* (doc, query) {
        const iter = textWalker(doc, function* (strs, makeRange) {
            for (const result of search(strs, query, {
                locales: doc.body.lang || doc.documentElement.lang || defaultLocale || 'en',
                granularity: matchWholeWords ? 'word' : 'grapheme',
                sensitivity: matchDiacritics && matchCase ? 'variant'
                : matchDiacritics && !matchCase ? 'accent'
                : !matchDiacritics && matchCase ? 'case'
                : 'base',
            })) {
                const { startIndex, startOffset, endIndex, endOffset } = result.range
                result.range = makeRange(startIndex, startOffset, endIndex, endOffset)
                yield result
            }
        }, acceptNode)
        for (const result of iter) yield result
    }
}

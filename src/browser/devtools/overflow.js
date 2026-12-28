(() => {
    const root = document.documentElement;
    const viewport = root.clientWidth;
    const extra = Math.max(0, root.scrollWidth - viewport);
    const lines = [
        extra ? 'Horizontal overflow  +' + extra + ' px' : 'No horizontal overflow',
        'Viewport    ' + viewport + ' px',
        'Page width  ' + root.scrollWidth + ' px'
    ];
    for (const el of document.querySelectorAll('body, body *')) {
        const {left, right, width} = el.getBoundingClientRect();
        if (!width || (left >= 0 && right <= viewport)) continue;
        const name = el.localName + (el.id ? '#' + el.id : '') +
            Array.from(el.classList, c => '.' + c).join('');
        lines.push(name + '   ' + Math.round(width) + ' px wide');
        if (lines.length === 23) { lines.push('Showing the first 20 boxes'); break; }
    }
    return lines.join('\n');
})()

(selector => {
    const matches = typeof selector === 'string'
        ? document.querySelectorAll(selector)
        : [document.elementFromPoint(selector.x, selector.y)];
    const el = matches[0];
    if (!el) return 'No matching element';
    const {x, y, width, height} = el.getBoundingClientRect();
    const s = getComputedStyle(el);
    const px = n => Math.round(n * 10) / 10;
    const name = el.localName + (el.id ? '#' + el.id : '') +
        Array.from(el.classList, c => '.' + c).join('');
    return [
        name + (matches.length > 1 ? '  (first of ' + matches.length + ')' : ''),
        'Size        ' + px(width) + ' × ' + px(height) + ' px',
        'Origin      ' + px(x) + ', ' + px(y),
        'Layout      ' + s.display + ' / ' + s.position,
        'Box sizing  ' + s.boxSizing,
        'Margin      ' + s.margin,
        'Padding     ' + s.padding,
        'Overflow    ' + s.overflow,
        'Text        ' + s.color,
        'Background  ' + s.backgroundColor,
        'Font        ' + s.fontSize + ' ' + s.fontFamily
    ].join('\n');
})

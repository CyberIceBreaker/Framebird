// Read only the current results page. Never click controls or submit challenges.
(() => {
    if (location.protocol !== 'https:' || !/(^|\.)yandex\.(com|ru|net)$/.test(location.hostname)) return null;
    if (/captcha/i.test(location.pathname) || document.querySelector('form[action*="checkcaptcha"], .CheckboxCaptcha, .SmartCaptcha')) return {verify:true};
    if (!location.pathname.startsWith('/images/search')) return null;

    const images = [], seen = new Set();
    function add(original, preview, page, title, size) {
        if (!original?.startsWith('https://') || original.length > 4096 || seen.has(original) || images.length >= 50) return;
        seen.add(original);
        const url = preview?.startsWith('https://') ? preview : original;
        const dims = size?.match(/(\d+)\s*[×x]\s*(\d+)/);
        images.push({url, pageUrl:page || original, pageTitle:title?.slice(0,160), width:dims?.[1], height:dims?.[2]});
    }
    for (const item of document.querySelectorAll('.CbirSites-Item')) {
        const thumb = item.querySelector('.CbirSites-ItemThumb a[href]');
        const img = thumb?.querySelector('img');
        const source = item.querySelector('a.Link_view_default, a.CbirSites-ItemDomain');
        add(thumb?.href, img?.currentSrc || img?.src, source?.href, img?.alt || source?.textContent, item.innerText);
    }
    for (const a of document.querySelectorAll('a[href*="img_url="]')) {
        const thumb = a.querySelector('img, [role="img"]');
        if (!thumb) continue;
        const original = new URL(a.href).searchParams.get('img_url');
        const css = thumb.style.backgroundImage.match(/url\(["']?(https:\/\/[^"')]+)/);
        add(original, thumb.currentSrc || thumb.src || css?.[1], original, thumb.alt || thumb.getAttribute('aria-label'));
    }
    const empty = !images.length && /No matching results|Ничего не найдено/i.test(document.body.innerText);
    return {verify:false, images, empty};
})()

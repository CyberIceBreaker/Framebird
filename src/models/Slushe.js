// Adapted from Bionus/imgbrd-grabber, Apache-2.0. Transpiled for Framebird.
"use strict";
function buildImage(raw) {
    const map = {
        "id": "id",
        "name": "title",
        "page_url": "url",
        "preview_url": "main_thumb",
    };
    const img = Grabber.mapFields(raw, map);
    img.tags = raw["keywords"].split(";");
    if (raw.type === "gallery" || img.page_url.includes("/galleries/")) {
        img.type = "gallery";
    }
    return img;
}
const source = {
    name: "Slushe",
    modifiers: [],
    forcedTokens: [],
    apis: {
        json: {
            name: "JSON",
            auth: [],
            maxLimit: 1000,
            search: {
                url: (query, opts) => {
                    const offset = (query.page - 1) * opts.limit;
                    const type = "videos";
                    if (query.search) {
                        return "/api/?output=json&command=media.search&q=" + encodeURIComponent(query.search) + "&type=" + type + "&offset=" + offset + "&amount=" + opts.limit;
                    }
                    return "/api/?output=json&command=media.newest&type=" + type + "&offset=" + offset + "&amount=" + opts.limit;
                },
                parse: (src) => {
                    const data = JSON.parse(src);
                    if (!data.success || !data.data) {
                        return { error: data.error || "Error" };
                    }
                    const images = data.data.map(buildImage);
                    return {
                        images,
                        imageCount: data.total_results,
                    };
                },
            },
        },
    },
};

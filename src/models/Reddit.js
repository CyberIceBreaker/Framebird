// Adapted from Bionus/imgbrd-grabber, Apache-2.0. Transpiled for Framebird.
"use strict";
function parseSearch(search) {
    const ret = { tags: [] };
    const parts = search.split(" ").map((p) => p.trim()).filter((p) => p.length > 0);
    for (const part of parts) {
        if (part.indexOf("subreddit:") === 0) {
            ret.subreddit = part.substr(10);
        }
        else if (part.indexOf("user:") === 0) {
            ret.user = part.substr(5);
        }
        else if (part.indexOf("sort:") === 0) {
            ret.sort = part.substr(5);
        }
        else if (part.indexOf("since:") === 0) {
            ret.since = part.substr(6);
        }
        else {
            ret.tags.push(part);
        }
    }
    return ret;
}
function makeArgs(args) {
    let ret = "";
    for (const key in args) {
        if (args[key] !== undefined && args[key] !== null) {
            ret += (ret.length === 0 ? "?" : "&") + key + "=" + encodeURIComponent(args[key]);
        }
    }
    return ret;
}
const map = {
    "md5": "id",
    "author": "author",
    "name": "title",
    "source": "url",
    "file_url": "url",
    "created_at": "created_utc",
    "preview_url": "thumbnail",
    "preview_width": "thumbnail_width",
    "preview_height": "thumbnail_height",
    "score": "score",
};
function parseImage(child) {
    if (child.kind !== "t3") {
        return null;
    }
    const raw = child.data;
    if (raw.thumbnail === "self") {
        return null;
    }
    const img = Grabber.mapFields(raw, map);
    if (raw.is_gallery === true) {
        img.type = "gallery";
        if (raw.gallery_data?.items) {
            img.gallery_count = raw.gallery_data.items.length;
        }
    }
    if (raw.preview?.images?.[0]?.source) {
        img.sample_url = raw.preview.images[0].source.url.replace("&amp;", "&");
        img.sample_width = raw.preview.images[0].source.width;
        img.sample_height = raw.preview.images[0].source.height;
    }
    if (raw.secure_media?.oembed) {
        img.width = raw.secure_media.oembed.width;
        img.height = raw.secure_media.oembed.height;
    }
    if (raw.is_video && raw.secure_media?.reddit_video) {
        img.file_url = raw.secure_media.reddit_video.fallback_url;
        img.width = raw.secure_media.reddit_video.width;
        img.height = raw.secure_media.reddit_video.height;
    }
    img.rating = raw.over_18 ? "explicit" : "safe";
    if (img.preview_url === "spoiler" || img.preview_url === "default" || img.preview_url === "nsfw") {
        const preview = raw.preview.images[0].resolutions[0];
        if (preview) {
            img.preview_url = preview.url;
            img.preview_width = preview.width;
            img.preview_height = preview.height;
        }
        else {
            img.preview_url = undefined;
        }
    }
    if (!img.preview_url && img.sample_url) {
        img.preview_url = img.sample_url;
    }
    return img;
}
const source = {
    name: "Reddit",
    modifiers: ["subreddit:", "user:", "sort:hot", "sort:new", "sort:top", "sort:rising", "sort:relevance", "sort:comments", "since:hour", "since:day", "since:week", "since:month", "since:year", "since:all}"],
    apis: {
        json: {
            name: "JSON",
            auth: [],
            maxLimit: 100,
            search: {
                parseErrors: true,
                url: (query, opts) => {
                    const search = parseSearch(query.search);
                    const prefix = search.subreddit ? `/r/${search.subreddit}` : "";
                    if (search.tags.length > 0) {
                        const args = {
                            q: search.tags.join(" "),
                            sort: search.sort,
                            t: search.since || "all",
                            restrict_sr: search.subreddit ? 1 : undefined,
                            limit: opts.limit,
                            raw_json: 1,
                        };
                        return prefix + "/search.json" + makeArgs(args);
                    }
                    else {
                        const args = {
                            t: search.since || "all",
                            limit: opts.limit,
                            raw_json: 1,
                        };
                        return prefix + (search.sort ? `/${search.sort}` : "") + ".json" + makeArgs(args);
                    }
                },
                parse: (src) => {
                    const data = JSON.parse(src);
                    if (data.kind !== "Listing") {
                        return { error: "No listing found in response" };
                    }
                    const images = [];
                    for (const child of data.data.children) {
                        const img = parseImage(child);
                        if (img !== null) {
                            images.push(img);
                        }
                    }
                    return { images };
                },
            },
            gallery: {
                url: (query) => {
                    return "/" + query.md5 + ".json?raw_json=1";
                },
                parse: (src) => {
                    const data = JSON.parse(src)[0];
                    if (data.kind !== "Listing") {
                        return { error: "No listing found in response" };
                    }
                    const child = data.data.children[0];
                    const gallery = parseImage(child);
                    if (!gallery) {
                        return { error: "Could not parse gallery" };
                    }
                    delete gallery.type;
                    delete gallery.gallery_count;
                    const images = [];
                    for (const galleryItem of child.data.gallery_data.items) {
                        const media = child.data.media_metadata[galleryItem.media_id];
                        const img = JSON.parse(JSON.stringify(gallery));
                        console.log(JSON.stringify(media));
                        if (!("s" in media)) {
                            console.warn("No 's' found in media");
                            continue;
                        }
                        img.file_url = media.s.u;
                        img.width = media.s.x;
                        img.height = media.s.y;
                        if (!("p" in media)) {
                            console.warn("No 'p' found in media");
                            continue;
                        }
                        const preview = media.p.length > 0 ? media.p[1] : media.p[0];
                        console.log(JSON.stringify(preview));
                        img.preview_url = preview.u;
                        img.preview_width = preview.x;
                        img.preview_height = preview.y;
                        images.push(img);
                    }
                    return {
                        images,
                        imageCount: images.length,
                    };
                },
            },
        },
    },
};

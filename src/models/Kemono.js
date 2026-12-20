// Adapted from Bionus/imgbrd-grabber, Apache-2.0. Transpiled for Framebird.
"use strict";

function kemonoPath({service,user,id}) {
    if (![service,user,id].every(x=>typeof x==="string" && /^[a-zA-Z0-9_-]+$/.test(x)))
        throw Error("Invalid post identity");
    return "/" + service + "/user/" + user + "/post/" + id;
}
function filesFor(post, gallery) {
    const identity={service:post.service,user:post.user,id:post.id};
    let page_url;
    try { page_url=kemonoPath(identity); } catch { return []; }
    const paths = new Set();
    for (const file of [post.file,...(post.attachments||[])]) {
        const path=file?.path;
        if (typeof path==="string" && /^\/[A-Za-z0-9_./-]+\.(png|jpe?g|gif|webp|webm|mp4|avif|bmp|jxl)$/i.test(path) && !path.includes(".."))
            paths.add(path.startsWith("/data/")?path:"/data"+path);
    }
    return Array.from(paths).slice(0,gallery?paths.size:1).map((file_url,i)=>({
        identity,page_url,file_url,preview_url:"/thumbnail"+file_url,
        id:gallery?String(i+1):[post.service,post.user,post.id].join("-"),
        type:!gallery&&paths.size>1?"gallery":"image",gallery_count:paths.size,
        author:post.user,created_at:post.published||post.added,tags:post.tags||[]
    }));
}
const source = {
    name:"Kemono",
    apis:{
        json:{
            maxLimit:50,
            search:{
                url:q=>"/api/v1/posts?o="+((q.page-1)*50)+"&q="+encodeURIComponent(q.search),
                parse:raw=>{
                    const obj=JSON.parse(raw);
                    return {images:(obj.posts||obj).flatMap(post=>filesFor(post,false))};
                }
            },
            gallery:{
                url:q=>"/api/v1"+kemonoPath(q.identity),
                parse:raw=>{
                    const obj=JSON.parse(raw);
                    return {images:filesFor(obj.post||obj[0]||obj,true)};
                }
            }
        },
        html: {
            name: "Regex",
            auth: [],
            forcedLimit: 50,
            search: {
                url: (query, opts) => {
                    const offset = (query.page - 1) * opts.limit;
                    return "/posts?o=" + offset + "&q=" + encodeURIComponent(query.search);
                },
                parse: (src) => {
                    const html = Grabber.parseHTML(src);
                    const articles = html.find("article.post-card");
                    const images = [];
                    for (const article of articles) {
                        const identity = {
                            service: article.attr("data-service"),
                            user: article.attr("data-user"),
                            id: article.attr("data-id"),
                        };
                        const image = {
                            identity,
                            id: identity["id"],
                            author_id: identity["user"],
                            name: article.find("header")[0].innerText().trim(),
                            created_at: article.find("time")[0].attr("datetime"),
                        };
                        const img = article.find("img");
                        if (img.length > 0) {
                            image.preview_url = img[0].attr("src");
                        }
                        const attachmentCount = parseInt(Grabber.regexToConst("count", "(?<count>\\d+) attachments?", article.innerHTML()), 10);
                        if (attachmentCount > 1) {
                            image.type = "gallery";
                            image.gallery_count = attachmentCount;
                        }
                        images.push(image);
                    }
                    return {
                        images,
                        imageCount: Grabber.regexToConst("count", "Showing \\d+ - \\d+ of (?<count>\\d+)", src),
                    };
                },
            },
        },
    },
};

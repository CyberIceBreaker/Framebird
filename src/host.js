// The host only exposes text, markup parsing and query parameters.
let console = {info(){},debug(){},log(){}, warn(){},error(){}};
const Grabber = {
  htmlDecode(s){return htmlDecode(String(s))},
  regexMatches(pattern, text){
    const rx = new RegExp(pattern.replace(/\(\?P</g,"(?<"),"g");
    const rows=[];
    for(const m of text.matchAll(rx)){
      rows.push({...m,...m.groups});
      if(rows.length>=10000) break;
    }
    return rows;
  },
  parseXML(s){return JSON.parse(xml(String(s)))},
  parseHTML(s){
    function element(html){
      return {find(q){return JSON.parse(select(html,String(q))).map(element)},
        innerText(){return readNode(html,"text","")},
        innerHTML(){return readNode(html,"html","")},
        attr(k){return readNode(html,"attr",String(k))||undefined}};
    }
    return element(s);
  }
};
function runAdapter(){
 const q=JSON.parse(queryJson),opts=JSON.parse(optsJson);
 const api=source.apis[mode],op=api[action];
 if(!op)return JSON.stringify({error:"Unsupported operation"});
 // Rust supplies the validated continuation separately.
 if(source.name==="E-Hentai" && action==="search") q.page=1;
 const requested=opts.limit;
 if(source.name==="E-Shuushuu" && q.search.trim()){
   const ids=q.search.trim().split(/\s+/).map(s=>s.replace(/^id:/,""));
   if(ids.some(id=>!/^\d+$/.test(id)))return JSON.stringify({error:"This source requires numeric tag IDs."});
   q.parsedSearch=ids.map(id=>({id,name:id})).reduce((left,right)=>({operator:"and",left,right}));
 }

 opts.limit=api.forcedLimit||Math.max(source.name==="ArtStation"?10:1,Math.min(opts.limit,api.maxLimit||opts.limit));
 const result=raw==null?op.url(q,opts,undefined):op.parse(raw,200,opts,q);
 if(result?.error)return JSON.stringify({error:String(result.error).slice(0,180)});
 if(raw==null)return JSON.stringify(typeof result==="string"?{url:result}:result);
 if(action==="details")return JSON.stringify(result);
 if(!Array.isArray(result?.images))return JSON.stringify({error:"Missing image list"});
 return JSON.stringify({pages:result.pageCount,images:result.images.slice(0,action==="search" && api.forcedLimit || requested).map((r,index)=>{
   const tags=Array.isArray(r.tags)?r.tags:[];
   const media=(r.medias||[]).slice().sort((a,b)=>a.width-b.width);
   const byType=k=>media.find(m=>m.type===k)?.url;
   const typed=k=>tags.filter(t=>t?.type===k).map(t=>t.name).join(" ");
   if(source.name==="ArtStation"&&action==="gallery"&&r.sample_url){
      r.preview_url=r.sample_url.replace("/large/","/smaller_square/");
   }
   return {...r,id:String(r.id??r.md5??r.identity?.id??r.identity?.key??r.page_url??r.file_url??index),
     preview_url:r.preview_url||byType("preview")||media[0]?.url||r.sample_url,
     file_url:r.file_url||byType("full")||media[media.length-1]?.url,
     tag_string_artist:typed("artist"),tag_string_character:typed("character"),tag_string_copyright:typed("copyright"),
     tags:tags.length?tags.map(t=>typeof t==="string"?t:t?.name).filter(Boolean).join(" "):r.tags};
 })});
}



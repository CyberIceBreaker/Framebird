// npm install --prefix target/icon-tools @resvg/resvg-js@2.6.2
const {Resvg} = require("../target/icon-tools/node_modules/@resvg/resvg-js");
const fs = require("node:fs");
const svg = fs.readFileSync("assets/framebird.svg");
const sizes = [16,20,24,32,40,48,64,128,256];
const header = Buffer.alloc(6 + 16*sizes.length);
header.writeUInt16LE(1,2);
header.writeUInt16LE(sizes.length,4);
let offset=header.length;
const pngs=sizes.map((width,i)=>{
    const png=new Resvg(svg,{fitTo:{mode:"width",value:width}}).render().asPng();
    if(width===256)fs.writeFileSync("assets/framebird.png",png);
    const at=6+i*16;
    header[at]=header[at+1]=width % 256;
    header.writeUInt16LE(1,at+4);
    header.writeUInt16LE(32,at+6);
    header.writeUInt32LE(png.length,at+8);
    header.writeUInt32LE(offset,at+12);
    offset+=png.length;
    return png;
});
fs.writeFileSync("assets/framebird.ico",Buffer.concat([header,...pngs]));

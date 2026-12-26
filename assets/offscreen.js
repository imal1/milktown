// This function runs only in a non-persistent, offscreen WKWebView.
// All document data arrives as a structured argument. Library names are resolved locally.
return await (async function render(a, operation) {
    "use strict";
    const source = a.source || "", kind = a.kind, root = "milktown://assets/";
    const loaded = window.__loaded || (window.__loaded = new Map());
    const script = name => {
        if (!loaded.has(name)) loaded.set(name, new Promise((resolve,reject) => {
            const s = document.createElement("script");
            s.src = root + name;
            s.onload = resolve;
            s.onerror = () => reject(new Error("Could not load offline resource " + name));
            document.head.append(s);
        }));
        return loaded.get(name);
    };
    function safeURL(value, image) {
        const normalized = value.replace(/[\x00-\x20]/g,"").toLowerCase();
        return /^(?:https?:|mailto:|tel:|#)/.test(normalized) ||
            (image && /^data:image\/(?:png|jpeg|gif|webp|svg\+xml);/.test(normalized)) ||
            (!normalized.startsWith("//") && !/^[^/?#]*:/.test(normalized));
    }
    function safeHTML(html) {
        const doc = new DOMParser().parseFromString(html,"text/html");
        const allowed = /^(?:div|p|abbr|strong|b|i|em|u|a|s|strike|del|sup|sub|hr|bdi|br|pre|code|span|h[1-6]|blockquote|ol|ul|li|img|figure|figcaption|details|summary|table|caption|thead|tbody|tr|th|td|tfoot|kbd|mark|small|section|aside|article|header|footer|nav|center|dl|dt|dd|ruby|rt|rp|samp|var|svg|g|circle|ellipse|path|rect|line|polyline|polygon|text|tspan|defs|stop|lineargradient|radialgradient)$/;
        for (const node of [...doc.body.querySelectorAll("*")]) {
            const name = node.localName.toLowerCase();
            if (!allowed.test(name)) {
                if (/^(?:script|style|iframe|object|embed|link|base|meta|form|video|audio|template)$/.test(name)) node.remove();
                else node.replaceWith(...node.childNodes);
                continue;
            }
            for (const attr of [...node.attributes]) {
                const k=attr.name.toLowerCase(), v=attr.value;
                let keep=/^(?:title|alt|width|height|align|start|colspan|rowspan|open|lang|dir|viewbox|fill|stroke|stroke-width|transform|d|r|x|y|rx|ry|cx|cy|x1|y1|x2|y2|points|offset|stop-color|opacity|font-size|text-anchor)$/.test(k);
                if (k==="style") {
                    const attrs = v.split(";").map(x=>x.trim()).filter(x =>
                        /^(?:width|height|font-size|font-style|font-weight|font-family|color|background-color|text-align|text-decoration|float|margin|padding|border(?:-radius)?|vertical-align|line-height|display|zoom|(?:page-)?break-(?:before|after|inside))\s*:\s*[-+%#.,\w\s()'"]+$/i.test(x) && !/url\s*\(/i.test(x));
                    node.setAttribute("style",attrs.join(";")); keep=true;
                }
                if (k==="href" && name==="a") keep=safeURL(v,false);
                if (k==="src" && name==="img") keep=safeURL(v,true);
                if (!keep || /url\s*\(/i.test(v)) node.removeAttribute(attr.name);
            }
        }
        return doc.body.innerHTML;
    }
    function toMarkdown(node, level=0) {
        if (node.nodeType===Node.TEXT_NODE) return node.textContent.replace(/\s+/g," ");
        if (node.nodeType!==Node.ELEMENT_NODE) return "";
        const tag=node.localName, children=(n=level)=>[...node.childNodes].map(c=>toMarkdown(c,n)).join("");
        const span=(pre,post=pre)=>pre+children().trim()+post;
        const block=s=>"\n\n"+s.trim()+"\n\n";
        const url=(k)=>encodeURI(node.getAttribute(k)||"").replace(/\(/g,"%28").replace(/\)/g,"%29");
        switch(tag){
            case "a":return node.getAttribute("href")?span("[","]("+url("href")+")"):children();
            case "img":return "!["+(node.getAttribute("alt")||"")+"]("+url("src")+")";
            case "strong":case "b":return span("**");
            case "em":case "i":return span("*");
            case "del":case "s":case "strike":return span("~~");
            case "u":return span("<u>","</u>");
            case "code":return span("`");
            case "sup":return span("^");
            case "sub":return span("~");
            case "br":return "  \n";
            case "hr":return block("---");
            case "pre":return "\n\n```\n"+node.textContent.replace(/\n$/,"")+"\n```\n\n";
            case "blockquote":return block(children().trim().split("\n").map(x=>"> "+x).join("\n"));
            case "ol":case "ul":{
                const text=[...node.children].map((li,i)=>{
                    const lead=tag==="ol"?Number((node.start||1)+i)+". ":"- ";
                    return "  ".repeat(level)+lead+toMarkdown(li,level+1).trim();
                }).join("\n");
                return level?"\n"+text+"\n":block(text);
            }
            case "table":{
                const rows=[...node.rows].map(row=>[...row.cells].map(c=>toMarkdown(c).trim().replace(/\|/g,"\\|").replace(/\n/g,"<br>")));
                if (!rows.length) return "";
                rows.splice(1,0,rows[0].map(()=>"---"));
                return block(rows.map(r=>"| "+r.join(" | ")+" |").join("\n"));
            }
            case "h1":case "h2":case "h3":case "h4":case "h5":case "h6":return block("#".repeat(Number(tag[1]))+" "+children().trim());
            case "p":case "section":case "div":case "article":return block(children());
            default:return children();
        }
    }
    if(operation==="paste-html"){
        const doc=new DOMParser().parseFromString(safeHTML(a.content),"text/html");
        return {text:toMarkdown(doc.body).replace(/\n\s*\n\s*\n/g,"\n\n").trim() || a.text || ""};
    }
    const isExport=operation==="export", inline=kind==="inline";
    const style=document.getElementById("mt-style"), paper=document.getElementById("mt-root");
    const paged=kind==="pdf"||kind==="print";
    const theme=paged?(a.css||"").replace(/@media\s+print\s*(?=\{)/gi,"@media all "):a.css||"";
    if(operation==="css"){
        document.documentElement.lang=a.lang;
        style.textContent=theme;
        paper.innerHTML='<div id="typora-sidebar"><a></a></div><article id="write"><p>Test <a href="#">link</a> <code>x</code> <mark>x</mark></p><pre class="md-fences">x</pre><blockquote>x</blockquote><hr><ol><li>one</li><li><ol><li><ol><li>x</li></ol></li></ol></li></ol><ul><li class="md-task-list-item task-list-done">done</li><li><ul><li><ul><li>x</li></ul></li></ul></li></ul><table><thead><tr><th>x</th></tr></thead><tbody><tr><td>x</td></tr><tr><td>x</td></tr></tbody></table></article>';
        const writer=paper.querySelector("#write");
        // Probe the same selector hierarchy as the exported markup. WebKit
        // supplies computed declarations only. Native rows own the counters.
        const node=(parent,tag,name)=>{
            const el=document.createElement(tag);
            el.className=name;
            parent.append(el);
            return el;
        };
        const rules=el=>{
            const own=getComputedStyle(el), before=getComputedStyle(el,"::before");
            const read=(cs,content="")=>["counter-reset","counter-set","counter-increment"].map(key=>{
                const v=cs.getPropertyValue(key);
                return v==="none"?"":v;
            }).concat(content);
            const r=[read(own)];
            if(before.display!=="none"&&before.content&&!["none","normal"].includes(before.content))r.push(read(before,before.content));
            return r;
        };
        const toc=node(node(writer,"div","md-toc"),"div","md-toc-content");
        const tree=node(paper.querySelector("#typora-sidebar"),"div","outline-content");
        tree.id="outline-content";
        const numbering={headings:[rules(writer)],outline:[rules(tree)],toc:[rules(toc.parentNode).concat(rules(toc))]};
        const tocSelectors=[];
        for(let i=1;i<=6;i++){
            const el=node(writer,"h"+i,"md-heading");el.textContent="Heading";
            numbering.headings.push(rules(el));
            const item=node(toc,"span","md-toc-item md-toc-h"+i);
            const anchor=node(item,"a","md-toc-inner");anchor.textContent="Heading";
            numbering.toc.push(rules(item).concat(rules(anchor)));
            tocSelectors.push(".md-toc-h"+i,".md-toc-h"+i+" .md-toc-inner");
            if([toc.parentNode,toc,item,anchor].some(el=>getComputedStyle(el).display==="none"))
                numbering.hiddenToc=(numbering.hiddenToc||0)|(1<<i);
            const row=node(tree,"div","outline-h"+i);
            const entry=node(row,"div","outline-item");
            const label=node(entry,"span","outline-label");label.textContent="Heading";
            numbering.outline.push(rules(row).concat(rules(entry),rules(label)));
        }
        node(writer,"div","md-diagram-panel-preview");
        const result={numbering};
        const canvas=document.createElement("canvas").getContext("2d");
        for(const selector of ["html","body","#write","#write p","#write a","#write code","#write pre","#write blockquote","#write mark","#write hr","#typora-sidebar","ol","ol ol","ol ol ol","ol > li + li","ul","ul ul","ul ul ul","ul > li + li","table","th","td","thead tr","tbody tr","tbody tr:nth-child(2)","tbody tr:nth-child(2) td","tbody tr:last-child td",".task-list-done",".md-diagram-panel-preview",".md-toc",".md-toc-content",...tocSelectors,"h1","h2","h3","h4","h5","h6"]){
            const cs=getComputedStyle(document.querySelector(selector));
            const values=result[selector]={};
            for(const name of ["background-color","color","font-size","font-family","font-weight","line-height","max-width","padding-left","padding-right","padding-top","border-bottom-width","border-top-left-radius","border-bottom-color","border-top-width","border-top-color","border-right-width","border-right-color","padding-bottom","font-style","text-align","margin-left","margin-right","border-left-width","border-left-color","margin-top","margin-bottom","list-style-type","text-decoration-line","text-transform"]){
                const value=cs.getPropertyValue(name);
                if(name.endsWith("color")){
                    canvas.clearRect(0,0,1,1);canvas.fillStyle=value;canvas.fillRect(0,0,1,1);
                    const [r,g,b,alpha]=canvas.getImageData(0,0,1,1).data;
                    if(alpha)values[name]=(r<<16)|(g<<8)|b;
                }else if(value.endsWith("px"))values[name]=parseFloat(value);
                else values[name]=value;
            }
        }
        return result;
    }
    // Expand only text. No active code or navigation directives from a
    // document may enter the renderer or run when the HTML is opened.
    const vars=Object.assign(Object.create(null),a.variables,{title:a.title,filename:a.filename});
    const markup=s=>(s||"").replace(/\$\{([\w.\-\p{L}]+)\}/gu,(match,k)=>{
        if(typeof vars[k]!=="string")return match;
        return vars[k].replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;")
                      .replace(/"/g,"&quot;").replace(/'/g,"&#39;");
    });
    let extraCSS="", headMarkup="", htmlTitle=a.title;
    if(isExport&&a.appendHead){
        const extra=new DOMParser().parseFromString(markup(a.appendHead),"text/html");
        for(const item of extra.head.children){
            if(item.localName==="meta"&&!item.hasAttribute("http-equiv")){
                const meta=document.createElement("meta");
                for(const name of ["name","property","content"]){
                    if(item.hasAttribute(name))meta.setAttribute(name,item.getAttribute(name));
                }
                if(meta.name||meta.hasAttribute("property"))headMarkup+=meta.outerHTML;
            }else if(item.localName==="style"&&kind!=="plain"&&!/(?:@import|url\s*\(|image-set|\\|<)/i.test(item.textContent)){
                extraCSS+="\n"+item.textContent;
            }else if(item.localName==="title"){
                htmlTitle=item.textContent;
            }
        }
    }
    const [mt,mb,ml,mr]=paged?a.margins:[0,0,0,0];
    paper.innerHTML="";
    style.textContent=theme+extraCSS+"\n*{box-sizing:border-box}html,body{margin:0;padding:0;-webkit-text-size-adjust:100%;overflow:visible} body{color:"+a.fg+";background:"+a.bg+"} svg,img{max-width:100%} #mt-root{display:flow-root;max-width:100%;} mjx-container[jax='SVG']{color:inherit;display:inline-block;line-height:0;text-indent:0} mjx-container[jax='SVG'][display='true']{display:block;margin:0!important;text-align:center}mjx-container svg{overflow:visible;max-width:100%;height:auto} .md-diagram-panel-preview svg{display:inline-block;vertical-align:middle} pre{tab-size:"+(a.codeIndent||4)+";white-space:pre-wrap}"+(paged?"#write{margin:0!important;max-width:none!important;padding:0!important;}":"");
    const target=document.createElement(isExport?"article":"div");paper.appendChild(target);
    if(isExport){
        target.id="write";
        if(kind==="image")style.textContent+="#write{font-size:"+a.size+"px!important;max-width:none!important;width:100%!important}";
        target.innerHTML=a.content||"";
        if(a.appendBody)target.insertAdjacentHTML("beforeend",safeHTML(markup(a.appendBody)));
    }
    else{
        target.style.cssText="display:"+(kind==="html"?"flow-root":"inline-block")+";padding:2px;max-width:100%;font-size:"+a.size+"px;line-height:1.25;vertical-align:top";
        target.dataset.mt=kind; target.textContent=source;
    }
    async function math(el,src,display){
        if(!window.MathJax){
            const extensions=["color","cancel","mhchem","mathtools","begingroup"];
            if(a.physics)extensions.push("physics");
            window.MathJax={
                loader:{paths:{mathjax:root+"math", fonts:root.slice(0,-1)},load:["ui/safe",...extensions.map(x=>"[tex]/"+x)]},
                tex:{packages:{"[+]":["ams",...extensions],"[-]":["html"]},tags:"none",maxMacros:4000,maxBuffer:48000},
                svg:{fontCache:"none",fontPath:root+"newcm"},
                options:{enableMenu:false,enableExplorer:false,enableEnrichment:false,enableSpeech:false,enableBraille:false,safeOptions:{allow:{URLs:"none",classes:"none",cssIDs:"none",styles:"safe"}}},
                startup:{typeset:false}
            };
            await script("math/tex-svg.js");
        }
        await MathJax.startup.promise;
        const options={display,em:a.size||16,ex:(a.size||16)*0.45,containerWidth:a.width};
        let node;
        for(let attempt=0;attempt<96&&!node;attempt++){
            try{
                // Reused WebKit surfaces must not retain a different document's TeX definitions.
                MathJax.tex2svg("\\begingroupSandbox",{display:false});
                if(kind==="mathml"||kind==="plain"&&a.mathHTML==="MathML"){
                    const mathml=MathJax.tex2mml(src,{display});
                    if(mathml.includes("<merror"))throw new Error("Invalid math expression");
                    if(kind==="mathml")return mathml;
                    const value=new DOMParser().parseFromString(mathml,"application/xml").documentElement;
                    if(value.localName!=="math")throw new Error("Invalid MathML");
                    for(const child of [value,...value.querySelectorAll("*")]){
                        if(child.namespaceURI!=="http://www.w3.org/1998/Math/MathML"||child.localName==="annotation-xml")throw new Error("Unsupported MathML");
                        for(const att of [...child.attributes])if(/^(on|href|style|src)|:href$/i.test(att.name))child.removeAttribute(att.name);
                    }
                    el.replaceChildren(value);
                    return;
                }
                node=MathJax.tex2svg(src,options)
            }
            catch(err){if(!err.retry)throw err;await err.retry}
        }
        if(!node)throw new Error("Too many font requests");
        const error=node.querySelector("[data-mjx-error]");
        if (error)throw new Error(error.getAttribute("data-mjx-error"));
        el.replaceChildren(node);
    }
    const setting=key=>getComputedStyle(document.documentElement).getPropertyValue("--"+key).trim();
    async function mermaidDiagram(el,src){
        await script("mermaid.js");
        if (/^\s*zenuml(?:\s|$)/mi.test(src)&&!window.__zen){
            await script("zenuml.js");
            await mermaid.registerExternalDiagrams([window["mermaid-zenuml"]]);window.__zen=true;
        }
        const style=setting("mermaid-theme"), curve=setting("mermaid-flowchart-curve");
        const fonts=setting("mermaid-font-family"), left=setting("mermaid--gantt-left-padding");
        const theme=["base","default","dark","forest","neutral"].includes(style)?style:style==="night"||a.dark?"dark":"default";
        mermaid.initialize({startOnLoad:false,securityLevel:"strict",theme,suppressErrorRendering:true,
            fontFamily:/^[\p{L}0-9_ ',-]{1,200}$/u.test(fonts.replaceAll('"',"'"))?fonts.replaceAll('"',"'"):"Helvetica Neue, sans-serif",
            flowchart:{htmlLabels:false,curve:["linear","basis","natural","step","stepBefore","stepAfter","cardinal","monotoneX","monotoneY"].includes(curve)?curve:"linear"},
            sequence:{showSequenceNumbers:setting("mermaid-sequence-numbers")==="on"},
            gantt:{leftPadding:/^\d+$/.test(left)?Math.min(1000,Number(left)):75}});
        const result=await mermaid.render("mt"+(++window.__seq),src);
        el.innerHTML=result.svg;
        const svg=el.querySelector("svg");
        if(svg&&svg.viewBox.baseVal.width>0){svg.style.maxWidth="100%";svg.style.width=Math.min(a.width-6,Math.ceil(svg.viewBox.baseVal.width))+"px";svg.style.height="auto"}
    }
    if(kind==="mathml"){
        return {mathml:await math(target,source,Boolean(a.display))};
    }
    window.__seq=window.__seq||0;
    const elements=[...paper.querySelectorAll("[data-mt]")];
    let failure="";
    for(const el of elements){
        const type=el.dataset.mt,src=el.textContent;
        el.removeAttribute("data-mt");
        try{
            if(type==="math"||type==="inline"){
                if(kind==="plain"&&a.mathHTML==="TeX")el.textContent=type==="math"?"\\["+src+"\\]":"\\("+src+"\\)";
                else await math(el,src,type==="math");
            }
            if(type==="html"){el.innerHTML=safeHTML(src)}
            if(type==="mermaid"){await mermaidDiagram(el,src)}
            if(type==="flow"||type==="sequence"){
                await script("raphael.js");
                el.replaceChildren();el.id="mt-diagram-"+(++window.__seq);
                if(type==="sequence"){
                    await script("underscore.js");await script("sequence.js");
                    Diagram.parse(src).drawSVG(el.id,{theme:setting("sequence-theme")==="hand"?"hand":"simple"});
                }else{
                    await script("flow.js");
                    flowchart.parse(src).drawSVG(el.id,{"line-color":a.fg,"font-color":a.fg,"element-color":a.fg,"fill":a.bg});
                }
            }
        }catch(err){
            failure=String(err.message||err);
            el.textContent=src;el.title=failure;
            if(!isExport)return {error:failure};
        }
    }
    if(isExport&&target.querySelector("pre code[class]")){
        await script("syntax/highlight.min.js");
        for (const el of target.querySelectorAll("pre code[class]")){
            const name=el.className.replace("language-","").toLowerCase();
            if(!name||!/^[\w+-]+$/.test(name))continue;
            if(!hljs.getLanguage(name))try{await script("syntax/languages/"+name+".min.js")}catch{}
            if(hljs.getLanguage(name))el.innerHTML=hljs.highlight(el.textContent,{language:name,ignoreIllegals:true}).value;
        }
    }
    if(isExport){
        for(const box of target.querySelectorAll("input[type=checkbox]")){
            const item=box.closest("li");
            if(!item)continue;
            item.classList.add("md-task-list-item");
            item.style.listStyleType="none";
            if(box.checked)item.classList.add("task-list-done");
        }
    }
    await document.fonts.ready;
    await Promise.race([Promise.all([...document.images].map(im=>im.decode().catch(()=>null))),new Promise(resolve=>setTimeout(resolve,6000))]);
    const rect=target.getBoundingClientRect();
    let width=Math.ceil(Math.max(rect.width,target.scrollWidth)),height=Math.ceil(Math.max(rect.height+rect.top,paper.scrollHeight));
    if(operation==="figure"&&a.imageFormat==="SVG"){
        const svg=target.querySelector("svg");
        if(!svg)return {error:"No SVG content"};
        const bounds=svg.getBoundingClientRect();
        const copy=svg.cloneNode(true);
        copy.removeAttribute("xmlns");
        copy.setAttribute("width",Math.ceil(bounds.width));
        copy.setAttribute("height",Math.ceil(bounds.height));
        copy.style.cssText="color:"+a.fg+";background:"+a.bg+";font-size:"+a.size+"px";
        for(const item of copy.querySelectorAll("script,iframe,object,embed"))item.remove();
        for(const item of copy.querySelectorAll("*")){
            for(const att of [...item.attributes])if(/^on/i.test(att.name)||(/href$/i.test(att.name)&&!att.value.startsWith("#")))item.removeAttribute(att.name);
        }
        return {svg:new XMLSerializer().serializeToString(copy)};
    }
    if(!isExport){
        if(target.querySelector("svg")){
            const svg=target.querySelector("svg"),sr=svg.getBoundingClientRect();
            width=Math.max(width,Math.ceil(sr.right+2));
            height=Math.ceil(Math.max(rect.height,sr.bottom+2));
        }
        return {width:Math.min(a.width,Math.max(1,width)),height:Math.max(1,height)};
    }
    if(a.clipboard){
        if(a.clipboard.id==="copy-word"){
            for(const el of target.querySelectorAll("h1,h2,h3,h4,h5,h6,p,a,code,pre,li,blockquote,td,th,mark,span")){
                const computed=getComputedStyle(el);
                for(const name of ["font-family","font-size","font-weight","font-style","color","background-color","text-align","border","line-height","text-decoration","white-space"]){
                    el.style.setProperty(name,computed.getPropertyValue(name));
                }
            }
        }
        return {html:target.innerHTML,warning:failure};
    }
    if(kind==="plain"||kind==="html"){
        // Convert the safe printable link only in the exported tree. An
        // inert template prevents a media request while serializing HTML.
        const template=document.createElement("template");
        template.content.append(target.cloneNode(true));
        for(const link of template.content.querySelectorAll("a[data-mt-media]")){
            const kind=link.dataset.mtMedia, url=link.getAttribute("href");
            if(!["video","audio"].includes(kind)||!url||!safeURL(url,false))continue;
            const media=template.content.ownerDocument.createElement(kind);
            media.setAttribute("controls","");
            media.setAttribute("preload","none");
            media.setAttribute("src",url);
            media.setAttribute("title",link.textContent);
            media.style.maxWidth="100%";
            const poster=link.dataset.mtPoster;
            if(kind==="video"&&poster&&safeURL(poster,true))media.setAttribute("poster",poster);
            if(link.dataset.mtTracks){
                for(const data of JSON.parse(link.dataset.mtTracks)){
                    if(!safeURL(data.src,false))continue;
                    const track=template.content.ownerDocument.createElement("track");
                    track.setAttribute("kind",data.kind);
                    track.setAttribute("src",data.src);
                    if(data.lang)track.setAttribute("srclang",data.lang);
                    if(data.label)track.setAttribute("label",data.label);
                    if(data.default)track.setAttribute("default","");
                    media.append(track);
                }
            }
            for(const key of ["media","tracks","poster"])link.removeAttribute("data-mt-"+key);
            media.append(link.cloneNode(true));
            link.replaceWith(media);
        }
        if(a.sidebar&&kind==="html"){
            const nav=document.createElement("details");
            nav.id="mt-outline";
            nav.open=true;
            const summary=document.createElement("summary");
            summary.textContent=a.outlineLabel;
            const tree=document.createElement("div");
            tree.className="outline-content";
            tree.id="outline-content";
            nav.append(summary,tree);
            for(const heading of target.querySelectorAll("h1[id],h2[id],h3[id],h4[id],h5[id],h6[id]")){
                const link=document.createElement("a");
                link.setAttribute("href","#"+encodeURIComponent(heading.id));
                link.style.paddingLeft=(Number(heading.localName[1])-1)*0.85+"em";
                link.textContent=heading.textContent;
                const row=document.createElement("div"),entry=document.createElement("div");
                row.className="outline-"+heading.localName;
                entry.className="outline-item";
                link.className="outline-label";
                entry.append(link);row.append(entry);tree.append(row);
            }
            if(tree.firstChild)template.content.prepend(nav);
        }
        const title=document.createElement("title");title.textContent=htmlTitle;
        const css=style.textContent.split("\n*{box-sizing")[0].replace(/<\/style/ig,"<\\/style");
        const html='<!doctype html>\n<html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">'+title.outerHTML+headMarkup+(kind==="plain"?"":"<style>"+css+"</style>")+'</head><body>'+template.innerHTML+'</body></html>';
        return {html,warning:failure};
    }
    const outline=[...target.querySelectorAll("h1,h2,h3,h4,h5,h6")].map(x=>[x.textContent,x.getBoundingClientRect().top,Number(x.localName[1])]);
    const breaks=[0],anchors=[],links=[];
    if(paged) {
        const page=a.height-mt-mb;
        const names=new Map();
        function anchor(name,y){
            if(!name||names.has(name))return;
            const id="mt-"+names.size;
            anchors.push([id,y]);names.set(name,id);
        }
        anchor("#",0);
        for(const el of target.querySelectorAll("[id],a[name]")){
            if(el.closest("svg"))continue;
            const y=el.getBoundingClientRect().top;
            anchor(el.id,y); anchor(el.getAttribute("name"),y);
        }
        for(const el of target.querySelectorAll("a[href]")){
            const href=el.getAttribute("href").trim();
            if(!/^(?:https?:\/\/|mailto:|tel:|#)/i.test(href)||el.closest("svg"))continue;
            let dest=href;
            if(href[0]==="#"){
                let fragment=href.slice(1)||"#";
                try{fragment=decodeURIComponent(fragment)}catch{}
                dest=names.get(fragment)||names.get(fragment.toLowerCase());
                if(!dest)continue;
            }else {
                try {dest=new URL(href).href} catch {continue}
            }
            for(const r of el.getClientRects())if(r.width>0&&r.height>0)
                links.push([dest,r.left,r.top,r.width,r.height]);
        }
        const forced=[],boxes=[],elements=[];
        const isBreak=v=>/^(?:always|page|left|right|recto|verso)$/.test(v);
        let content=false,footnotes=false;
        for(const el of target.querySelectorAll("p,div,li,pre,figure,tr,h1,h2,h3,h4,h5,h6,blockquote,.diagram,.math-display,img,svg,hr,table,aside,section")){
            if(el.ownerSVGElement||el.closest("mjx-container"))continue;
            const r=el.getBoundingClientRect(),style=getComputedStyle(el);
            const note=el.classList.contains("footnote-definition");
            if(content && (isBreak(style.breakBefore)||isBreak(style.pageBreakBefore)||
                a.pdfBreak&&(el.tagName==="H1"||note&&!footnotes)))forced.push(r.top);
            if(note)footnotes=true;
            if(isBreak(style.breakAfter)||isBreak(style.pageBreakAfter))forced.push(r.bottom);
            if(!r.height)continue;
            content=true;
            elements.push([el,r.top,r.bottom]);
            const end=r.bottom+(/^H[1-6]$/.test(el.tagName)?36:0);
            if(end-r.top<page-1) {
                boxes.push([r.top,end]);
            } else if(/^(P|PRE|LI|TR)$/.test(el.tagName)){
                // Break long code and prose between glyph runs. Prevent an
                // isolated first or last line at a paragraph boundary.
                const range=new Range();
                range.selectNodeContents(el);
                const lines=[];
                for(const b of range.getClientRects()){
                    if(!b.width||!b.height||b.height>page/3)continue;
                    const prev=lines[lines.length-1];
                    if(prev&&Math.abs(b.top-prev[0])<2)prev[1]=Math.max(prev[1],b.bottom);
                    else lines.push([b.top,b.bottom]);
                }
                // Use the centre of the leading, not the top of a glyph's
                // bounding box. WebKit rounds the PDF clip to whole pixels.
                for(let i=1;i<lines.length;i++){
                    const prev=lines[i-1],line=lines[i];
                    if(line[0]>prev[1]){
                        const gap=(prev[1]+line[0])/2;
                        prev[1]=gap;line[0]=gap;
                    }
                }
                if(lines.length>=4&&el.tagName==="P"){
                    lines[0][1]=lines[1][1];
                    lines[lines.length-2][1]=lines[lines.length-1][1];
                }
                for(const box of lines)boxes.push(box);
            }
        }
        forced.sort((a,b)=>a-b);
        boxes.sort((a,b)=>b[0]-a[0]);
        let boundary=0;
        while(true){
            const top=breaks[breaks.length-1],limit=top+page;
            while(boundary<forced.length&&forced[boundary]<=top+1)boundary++;
            let next=forced[boundary]||Infinity;
            if(next>limit){
                if(limit>=height-0.01)break;
                next=limit;
                for(const [t,b] of boxes){
                    if(t<=top+1)break;
                    if(t<next&&b>next)next=t;
                }
            }
            if(next>=height-0.01)break;
            breaks.push(next);
        }
        // WKWebView can include clipped glyphs just outside a PDF rectangle.
        // Keep line boxes in place while excluding off-page neighbours.
        let hidden=[];
        window.__printPage=index=>{
            for(const [el,v,p] of hidden)el.style.setProperty("visibility",v,p);
            hidden=[];
            const top=breaks[index],bottom=breaks[index+1]||Infinity;
            for(const [el,t,b] of elements)if((b<=top+0.01&&b>=top-80)||(t>=bottom-0.01&&t<=bottom+80)){
                hidden.push([el,el.style.getPropertyValue("visibility"),el.style.getPropertyPriority("visibility")]);
                el.style.setProperty("visibility","hidden","important");
            }
            return document.documentElement.offsetHeight;
        };
    }
    return {width:a.width-ml-mr,height,breaks,outline,anchors,links,warning:failure};
})(args,op);


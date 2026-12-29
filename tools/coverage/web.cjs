// Instrument the WKWebView async function body without changing the signed app.
const fs = require("node:fs");
const path = require("node:path");
const { createInstrumenter } = require("istanbul-lib-instrument");

const [mode, dir] = process.argv.slice(2);
const source = "assets/offscreen.js";
const mapping = path.join(dir, "mapping.json");
if (mode === "instrument") {
    const instrumenter = createInstrumenter({
        autoWrap: true,
        coverageGlobalScope: "globalThis",
        coverageGlobalScopeFunc: false,
    });
    const body = instrumenter.instrumentSync(fs.readFileSync(source, "utf8"), source);
    fs.writeFileSync(mapping, JSON.stringify(instrumenter.lastFileCoverage()));
    // PDF layout invokes __printPage later, outside the original call.
    fs.writeFileSync(path.join(dir, "offscreen.js"), `
        const report = () => window.webkit.messageHandlers.coverage.postMessage(
            JSON.stringify(globalThis.__coverage__["${source}"].s)
        );
        try {
            ${body}
        } finally {
            report();
            const print = window.__printPage;
            if (print) window.__printPage = index => {
                try { return print(index); } finally { report(); }
            };
        }
    `);
}
else if (mode === "report") {
    const { createFileCoverage } = require("istanbul-lib-coverage");
    const coverage = createFileCoverage(JSON.parse(fs.readFileSync(mapping, "utf8")));
    const folder = path.join(dir, "counts");
    const files = fs.readdirSync(folder);
    if (!files.length) throw new Error("No WKWebView coverage received");
    for (const file of files) {
        const counters = JSON.parse(fs.readFileSync(path.join(folder, file), "utf8"));
        for (const id of Object.keys(coverage.s)) {
            if (!Number.isSafeInteger(counters[id]) || counters[id] < 0) {
                throw new Error("Invalid WKWebView coverage");
            }
            // Reusable surfaces may report the same cumulative counters more than once.
            coverage.s[id] = Math.max(coverage.s[id], counters[id]);
        }
    }
    console.log("SF:" + source);
    for (const [line, count] of Object.entries(coverage.getLineCoverage())) {
        console.log(`DA:${line},${count}`);
    }
    console.log("end_of_record");
} else {
    throw new Error("Expected instrument or report");
}

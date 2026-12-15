// From the repository root, run node assets/habblaud/rebuild.mjs.
// Only needed to update the bundled office. Cargo embeds the resulting JS.
import { execFileSync as run } from "node:child_process";
import { existsSync, readFileSync, copyFileSync } from "node:fs";
import { resolve } from "node:path";
import { createRequire } from "node:module";

const revision = "c6b5362d50968f04fa78f191ab871358b9f40660";
const root = resolve("target/habblaud-src");
const tools = resolve("target/habblaud-tools");
const dest = resolve("assets/habblaud");
if (!existsSync(root)) {
  run("git", ["clone","--no-checkout","https://github.com/marmottajr/habblaud.git",root]);
  run("git", ["-C",root,"checkout","--detach",revision]);
}
const git = (...args) => run("git", ["-C",root,...args],{encoding:"utf8"}).trim();
if (git("rev-parse","HEAD") !== revision || git("status","--porcelain"))
  throw Error("Expected a clean Habblaud checkout at " + revision);
run("npm", ["install","--prefix","target/habblaud-tools","--no-save","--ignore-scripts","--no-fund","--no-audit","esbuild@0.28.2"],{shell:process.platform==="win32"});
const esbuild = createRequire(import.meta.url)(tools + "/node_modules/esbuild");
copyFileSync(root+"/LICENSE",dest+"/LICENSE");
await esbuild.build({
  entryPoints:[dest+"/watch.js"], outfile:dest+"/office.min.js",
  alias:{"upstream":root}, format:"iife", bundle:true, minify:true, target:"chrome110",
  banner:{js:"/*! Habblaud © 2026 Márcio Junior, MIT. See assets/habblaud/LICENSE. */"},
  plugins:[{name:"tandem", setup(build){
    build.onLoad({filter:/world[\\/]index\.ts$/}, ({path})=>{
      const src = readFileSync(path,"utf8");
      // Use the renderer's own pathfinder, seats and camera for project handoffs.
      const entry = "select: (sel, opts) =>";
      if (!src.includes(entry)) throw Error("Habblaud world interface changed");
      const click = "click: (hit, at) => (visitMode ? visitClick(hit, at) : setSelection(hit))";
      const draw = "renderer.pruneHeads();";
      // Headless Chromium has no guaranteed 60 Hz display. Subtracting a
      // full refresh interval overshoots the budget on fast displays.
      const timer = "1000 / cap - 1000 / 60";
      if (!src.includes(timer)) throw Error("Office pacing changed");
      const pacing = "const cap = frameCapFor({";
      if (!src.includes(pacing)) throw Error("Frame loop changed");
      const before = "renderer.frame(now, dt, options,";
      if(!src.includes(before)) throw Error("Office frame hook changed");
      if (!src.includes(click) || !src.includes(draw)) throw Error("Office input or draw hook changed");
      return {loader:"ts",contents:src.replace(entry,"sim, camera, markMoved, followVisitor, pick, "+entry)
        .replace(pacing,"const cap = window.officeCap?.(frameCap, cameraMoved || camera.animating) ?? frameCapFor({")
        .replace(timer,"1000 / cap - 2")
        .replace("lastInputAt = performance.now();\n    wake();","lastInputAt = performance.now();")
        .replace(before,"window.officeBefore?.(); "+before)
        .replace(click,"click: (hit, at) => window.officeClick(hit, at)")
        .replace(draw,"window.officeDraw?.(view, viewDpr); "+draw)};
    });
    // Procedural decorations only. Never fetch optional images or a manifest.
    build.onLoad({filter:/world[\\/]assets\.ts$/},()=>({contents:"export async function loadWorldAssets(){return null}"}));
  }}]
});

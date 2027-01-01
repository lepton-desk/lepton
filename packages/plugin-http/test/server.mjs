// The server `zig/http_windows_test.zig` asks: `node server.mjs <command> [arguments]` listens,
// runs the command, and ends with its exit code. Two ports are two origins.
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { gzipSync } from "node:zlib";

const hits = new Map();
let gone = 0;

/** What the request was, one header on a line, then its body. */
function echo(request, path, response) {
  const pieces = [];
  request.on("data", (piece) => pieces.push(piece));
  request.on("end", () => {
    const headers = Object.entries(request.headers).map(([name, value]) => `${name}: ${value}\n`);
    response.end(`${request.method} ${path}\n${headers.join("")}\n${Buffer.concat(pieces)}`);
  });
}

function answer(request, response) {
  // The second origin's pages are below /open; the same pages otherwise.
  const path = request.url.replace(/^\/open\//, "/");
  const [name, query = ""] = path.split(/\?(.*)/s);
  hits.set(name, (hits.get(name) ?? 0) + 1);
  if (name.startsWith("/echo")) return echo(request, path, response);
  if (name.startsWith("/go/")) {
    response.writeHead(Number(name.slice(4)), { location: query });
    return response.end("moved");
  }
  switch (name) {
    case "/hello":
      response.writeHead(201, { "X-Test": "one", "Set-Cookie": "a=b; Path=/" });
      return response.end("hello");
    case "/hits":
      return response.end(String(query === "gone" ? gone : (hits.get(query) ?? 0)));
    case "/large":
      return response.end(Buffer.from({ length: 200_000 }, (_, i) => 97 + (i % 26)));
    case "/gzip":
      response.writeHead(200, { "Content-Encoding": "gzip" });
      return response.end(gzipSync("unpacked"));
    case "/none":
      response.writeHead(204);
      return response.end();
    case "/loop":
      response.writeHead(302, { location: "/loop" });
      return response.end();
    case "/slow":
      response.on("close", () => {
        gone += 1;
      });
      return response.write("first");
    default:
      return response.end("here");
  }
}

const servers = [47631, 47632].map((port) => createServer(answer).listen(port, "127.0.0.1"));
await Promise.all(servers.map((server) => new Promise((up) => server.once("listening", up))));

const [command, ...rest] = process.argv.slice(2);
spawn(command, rest, { stdio: "inherit" }).on("exit", (code) => process.exit(code ?? 1));

const http = require("node:http");

const port = Number(process.argv[2] || "3789");

const server = http.createServer((req, res) => {
  if (req.url === "/health") {
    res.writeHead(200, { "content-type": "application/json" });
    return res.end(JSON.stringify({ ok: true }));
  }
  res.writeHead(200, { "content-type": "text/html" });
  return res.end("<h1>Agent Desktop Dummy OpenClaw Server</h1>");
});

server.listen(port, "127.0.0.1", () => {
  console.log(`Dummy OpenClaw server listening on ${port}`);
});

process.on("SIGTERM", () => {
  console.log("Received SIGTERM, shutting down.");
  server.close(() => process.exit(0));
});

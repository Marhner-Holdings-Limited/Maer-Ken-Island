import 'dotenv/config';
import { createApp, isLoopbackHost } from './app.js';

const port = Number(process.env.PORT ?? 8002);
if (!Number.isInteger(port) || port < 1 || port > 65535) {
  console.error(`invalid PORT '${process.env.PORT}'`);
  process.exit(1);
}
// Loopback by default: the only client is the local simulation engine. Set
// HOST and COMPUTER_SERVICE_TOKEN to expose it deliberately.
const host = (process.env.HOST ?? '127.0.0.1').trim();
const token = process.env.COMPUTER_SERVICE_TOKEN?.trim() ?? '';
if (!isLoopbackHost(host) && token.length === 0) {
  console.error(`refusing to bind non-loopback host '${host}' without COMPUTER_SERVICE_TOKEN`);
  process.exit(1);
}
const server = createApp({}, { token: token || undefined }).listen(port, host, () => {
  console.log(`computer-service listening on ${host}:${port}`);
});

for (const signal of ['SIGTERM', 'SIGINT']) {
  process.on(signal, () => {
    server.close(() => process.exit(0));
  });
}

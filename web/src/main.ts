type JevEvent = {
  v: number;
  id: string;
  ts: string;
  trace_id: string;
  seq: number;
  type: string;
  source: string;
  payload?: unknown;
};

const log = document.getElementById("log")!;
const ws = new WebSocket(`ws://${location.host}/events`);
ws.onmessage = (msg) => {
  const e: JevEvent = JSON.parse(msg.data);
  const li = document.createElement("li");
  li.textContent = `${e.seq} ${e.type} ${e.trace_id}`;
  log.prepend(li);
};

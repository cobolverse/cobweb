// Compiles and runs one program at a time for the lessons, as promises over
// the same two workers the playground uses.

export class Engine {
  // onStatus(message) reports loading. `ready` rejects if the compiler can't load.
  constructor({ onStatus = () => {}, timeoutMs = 10000 } = {}) {
    this.timeoutMs = timeoutMs;
    this.nextId = 0;
    this.waiting = null; // resolves the compile in progress
    this.compiler = new Worker(new URL("./compiler-worker.js", import.meta.url), { type: "module" });
    this.ready = new Promise((resolve, reject) => {
      this.compiler.onmessage = ({ data: m }) => {
        if (m.type === "status") onStatus(m.msg);
        else if (m.type === "ready") resolve(m);
        else if (m.type === "fatal") reject(new Error(m.msg));
        else if (m.type === "compiled") this.waiting?.(m);
      };
      this.compiler.onerror = (e) => reject(new Error(e.message || "the compiler worker did not start"));
    });
    this.compiler.postMessage({ type: "init" });
    this.startRunner();
  }

  startRunner() {
    this.runner?.terminate();
    this.runner = new Worker(new URL("./runner-worker.js", import.meta.url), { type: "module" });
  }

  // What grader.js wants from run(): {compileError, line} or rivet's reply.
  async run(source, files = {}) {
    await this.ready;
    const c = await new Promise((resolve) => {
      this.waiting = resolve;
      this.compiler.postMessage({ type: "compile", id: ++this.nextId, source, copybooks: {} });
    });
    if (!c.ok) return { compileError: c.error, line: c.line };
    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        this.startRunner();
        resolve({ stdout: "", error: `The program was still running after ${this.timeoutMs / 1000} seconds, so it was stopped. Does its loop ever end?` });
      }, this.timeoutMs);
      this.runner.onmessage = ({ data: m }) => {
        if (m.type === "ready") return;
        clearTimeout(timer);
        resolve(m.type === "done" ? m : { stdout: "", error: "rivet could not load: " + m.msg });
      };
      this.runner.postMessage({ id: this.nextId, rust: c.rust, files });
    });
  }
}

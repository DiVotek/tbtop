import { expect, test } from "bun:test";
import type { QuickJSAsyncWASMModule } from "quickjs-emscripten";
import { ModulePool } from "../src/adapters/quickjsPool";

test("a module that fails to build frees its slot for the next waiting script", async () => {
	const made = { id: "module" } as unknown as QuickJSAsyncWASMModule;
	let calls = 0;
	const pool = new ModulePool(async () => {
		calls++;
		await Bun.sleep(10);
		if (calls === 1) {
			throw new Error("no wasm");
		}
		return made;
	}, 1);
	const later = Date.now() + 1000;
	const [first, second] = await Promise.allSettled([
		pool.use(async (module) => module, later),
		pool.use(async (module) => module, later),
	]);
	expect(first.status).toBe("rejected");
	expect(second).toEqual({ status: "fulfilled", value: made });
});

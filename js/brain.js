let wasm_bindgen = (function(exports) {
    let script_src;
    if (typeof document !== 'undefined' && document.currentScript !== null) {
        script_src = new URL(document.currentScript.src, location.href).toString();
    }

    /**
     * The app as the page's worker sees it.
     */
    class Brain {
        __destroy_into_raw() {
            const ptr = this.__wbg_ptr;
            this.__wbg_ptr = 0;
            BrainFinalization.unregister(this);
            return ptr;
        }
        free() {
            const ptr = this.__destroy_into_raw();
            wasm.__wbg_brain_free(ptr, 0);
        }
        /**
         * @param {string} method
         * @param {string} path
         * @param {string | null} [body]
         * @returns {Promise<string>}
         */
        call(method, path, body) {
            let ptr0, len0, ptr1, len1, ptr2, len2;
            try {
                ptr0 = passStringToWasm0(method, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
                len0 = WASM_VECTOR_LEN;
                ptr1 = passStringToWasm0(path, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
                len1 = WASM_VECTOR_LEN;
                ptr2 = isLikeNone(body) ? 0 : passStringToWasm0(body, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
                len2 = WASM_VECTOR_LEN;
            } catch (e) {
                if (ptr2) { wasm.__wbindgen_free(ptr2, len2 * 1, 1); }
                if (ptr1) { wasm.__wbindgen_free(ptr1, len1 * 1, 1); }
                if (ptr0) { wasm.__wbindgen_free(ptr0, len0 * 1, 1); }
                throw e;
            }
            const ret = wasm.brain_call(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2);
            return ret;
        }
        /**
         * Something another tab wrote.
         * @param {string} table
         * @param {string} key
         * @param {string | null} [value]
         */
        heard(table, key, value) {
            let ptr0, len0, ptr1, len1, ptr2, len2;
            try {
                ptr0 = passStringToWasm0(table, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
                len0 = WASM_VECTOR_LEN;
                ptr1 = passStringToWasm0(key, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
                len1 = WASM_VECTOR_LEN;
                ptr2 = isLikeNone(value) ? 0 : passStringToWasm0(value, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
                len2 = WASM_VECTOR_LEN;
            } catch (e) {
                if (ptr2) { wasm.__wbindgen_free(ptr2, len2 * 1, 1); }
                if (ptr1) { wasm.__wbindgen_free(ptr1, len1 * 1, 1); }
                if (ptr0) { wasm.__wbindgen_free(ptr0, len0 * 1, 1); }
                throw e;
            }
            wasm.brain_heard(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2);
        }
        /**
         * Tells `say` how a review goes, until it ends or `say` answers `false`.
         * @param {number} id
         * @param {Function} say
         * @returns {Promise<void>}
         */
        listen(id, say) {
            const ret = wasm.brain_listen(this.__wbg_ptr, id, say);
            return ret;
        }
        /**
         * `kept` is what was written before: `[table, key, value]` each.
         * @param {string} kept
         * @param {number} engines
         */
        constructor(kept, engines) {
            const val2 = +engines;
            const ptr0 = passStringToWasm0(kept, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len0 = WASM_VECTOR_LEN;
            const ret = wasm.brain_new(ptr0, len0, val2);
            if (ret[2]) {
                throw takeFromExternrefTable0(ret[1]);
            }
            this.__wbg_ptr = ret[0];
            BrainFinalization.register(this, this.__wbg_ptr, this);
            return this;
        }
    }
    if (Symbol.dispose) Brain.prototype[Symbol.dispose] = Brain.prototype.free;
    exports.Brain = Brain;
    function __wbg_get_imports() {
        const import0 = {
            __proto__: null,
            __wbg_Error_562e9416b3d784fb: function(arg0, arg1) {
                const ret = Error(getStringFromWasm0(arg0, arg1));
                return ret;
            },
            __wbg___wbindgen_is_function_4c000aa02c8b9599: function(arg0) {
                const ret = typeof(arg0) === 'function';
                return ret;
            },
            __wbg___wbindgen_is_null_8442f39dfd49072b: function(arg0) {
                const ret = arg0 === null;
                return ret;
            },
            __wbg___wbindgen_is_undefined_d7900680c4b516fa: function(arg0) {
                const ret = arg0 === undefined;
                return ret;
            },
            __wbg___wbindgen_jsval_eq_a6eb8430514a3851: function(arg0, arg1) {
                const ret = arg0 === arg1;
                return ret;
            },
            __wbg___wbindgen_number_get_b43464d9a51bf96f: function(arg0, arg1) {
                const obj = arg1;
                const ret = typeof(obj) === 'number' ? obj : undefined;
                getDataViewMemory0().setFloat64((arg0 >>> 0) + 8 * 1, isLikeNone(ret) ? 0 : ret, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, !isLikeNone(ret), true);
            },
            __wbg___wbindgen_string_get_79aced79d7fa0b56: function(arg0, arg1) {
                const obj = arg1;
                const ret = typeof(obj) === 'string' ? obj : undefined;
                var ptr1 = isLikeNone(ret) ? 0 : passStringToWasm0(ret, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
                var len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            },
            __wbg___wbindgen_throw_a69a1cfc42edeaa0: function(arg0, arg1) {
                throw new Error(getStringFromWasm0(arg0, arg1));
            },
            __wbg__wbg_cb_unref_9baf4a35d4541521: function(arg0) {
                arg0._wbg_cb_unref();
            },
            __wbg_broke_2123c95ec2214d92: function(arg0, arg1) {
                host.broke(getStringFromWasm0(arg0, arg1));
            },
            __wbg_call_a3262fb19e5defc3: function() { return handleError(function (arg0, arg1, arg2) {
                const ret = arg0.call(arg1, arg2);
                return ret;
            }, arguments); },
            __wbg_fetch_dffa67be3f412b09: function() { return handleError(function (arg0, arg1, arg2, arg3) {
                const ret = host.fetch(getStringFromWasm0(arg0, arg1), getStringFromWasm0(arg2, arg3));
                return ret;
            }, arguments); },
            __wbg_get_f60da4b03334108f: function() { return handleError(function (arg0, arg1) {
                const ret = Reflect.get(arg0, arg1);
                return ret;
            }, arguments); },
            __wbg_length_94aad34b79625a4e: function(arg0) {
                const ret = arg0.length;
                return ret;
            },
            __wbg_maia_273fde7c81963273: function() { return handleError(function (arg0, arg1, arg2) {
                var v0 = getArrayF32FromWasm0(arg0, arg1).slice();
                wasm.__wbindgen_free(arg0, arg1 * 4, 4);
                const ret = host.maia(v0, arg2);
                return ret;
            }, arguments); },
            __wbg_new_2c0f788268b5f9e2: function(arg0) {
                const ret = new Float32Array(arg0);
                return ret;
            },
            __wbg_new_typed_f67d2741c99cb848: function(arg0, arg1) {
                try {
                    var state0 = {a: arg0, b: arg1};
                    var cb0 = (arg0, arg1) => {
                        const a = state0.a;
                        state0.a = 0;
                        try {
                            return wasm_bindgen_6df97a1dd1869033___convert__closures_____invoke___js_sys_b821d389a5234f03___Function_fn_wasm_bindgen_6df97a1dd1869033___JsValue_____wasm_bindgen_6df97a1dd1869033___sys__Undefined___js_sys_b821d389a5234f03___Function_fn_wasm_bindgen_6df97a1dd1869033___JsValue_____wasm_bindgen_6df97a1dd1869033___sys__Undefined_______true_(a, state0.b, arg0, arg1);
                        } finally {
                            state0.a = a;
                        }
                    };
                    const ret = new Promise(cb0);
                    return ret;
                } finally {
                    state0.a = 0;
                }
            },
            __wbg_now_6ee7c0d30965adb1: function() {
                const ret = Date.now();
                return ret;
            },
            __wbg_prototypesetcall_cdfae22d90b032cf: function(arg0, arg1, arg2) {
                Float32Array.prototype.set.call(getArrayF32FromWasm0(arg0, arg1), arg2);
            },
            __wbg_queueMicrotask_843aafe15bfde377: function(arg0) {
                queueMicrotask(arg0);
            },
            __wbg_queueMicrotask_ecc9d783687d74a2: function(arg0) {
                const ret = arg0.queueMicrotask;
                return ret;
            },
            __wbg_random_1dc2190386c510d2: function() {
                const ret = Math.random();
                return ret;
            },
            __wbg_read_47b630a56d4b3f8b: function() { return handleError(function (arg0, arg1, arg2, arg3) {
                const ret = host.read(getStringFromWasm0(arg0, arg1), getStringFromWasm0(arg2, arg3));
                return ret;
            }, arguments); },
            __wbg_resolve_7beb272f3dce1fba: function(arg0) {
                const ret = Promise.resolve(arg0);
                return ret;
            },
            __wbg_search_aad7183e81cc02ca: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4, arg5) {
                const ret = host.search(arg0 >>> 0, getStringFromWasm0(arg1, arg2), getStringFromWasm0(arg3, arg4), arg5 >>> 0);
                return ret;
            }, arguments); },
            __wbg_static_accessor_GLOBAL_5b59c807dad946c8: function() {
                const ret = typeof global === 'undefined' ? undefined : global;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_static_accessor_GLOBAL_THIS_50347cf7bb427660: function() {
                const ret = typeof globalThis === 'undefined' ? undefined : globalThis;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_static_accessor_SELF_88fdba72e177fcf4: function() {
                const ret = typeof self === 'undefined' ? undefined : self;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_static_accessor_WINDOW_7cd050778d82f47e: function() {
                const ret = typeof window === 'undefined' ? undefined : window;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_then_50c4cf7c4d3bbb80: function(arg0, arg1, arg2) {
                const ret = arg0.then(arg1, arg2);
                return ret;
            },
            __wbg_then_e2c8d38f1d0ac48e: function(arg0, arg1) {
                const ret = arg0.then(arg1);
                return ret;
            },
            __wbg_write_e5e1e98f8fd66253: function(arg0, arg1, arg2, arg3, arg4, arg5) {
                let v0;
                if (arg4 !== 0) {
                    v0 = getStringFromWasm0(arg4, arg5);
                    wasm.__wbindgen_free(arg4, arg5 * 1, 1);
                }
                host.write(getStringFromWasm0(arg0, arg1), getStringFromWasm0(arg2, arg3), v0);
            },
            __wbindgen_generic_0000000000000001: function(arg0, arg1) {
                // Cast intrinsic for `Closure(Closure { owned: true, function: Function { arguments: [Externref], shim_idx: 37, ret: Result(Unit), inner_ret: Some(Result(Unit)) }, mutable: true }) -> Externref`.
                const ret = makeMutClosure(arg0, arg1, wasm_bindgen_6df97a1dd1869033___convert__closures_____invoke___wasm_bindgen_6df97a1dd1869033___JsValue__core_6a51abefd5362b2___result__Result_____wasm_bindgen_6df97a1dd1869033___JsError___true_);
                return ret;
            },
            __wbindgen_generic_0000000000000002: function(arg0, arg1) {
                // Cast intrinsic for `Ref(String) -> Externref`.
                const ret = getStringFromWasm0(arg0, arg1);
                return ret;
            },
            __wbindgen_generic_0000000000000003: function(arg0, arg1) {
                let deferred0_0;
                let deferred0_1;
                try {
                    deferred0_0 = arg0;
                    deferred0_1 = arg1;
                    // Cast intrinsic for `String -> Externref`.
                    const ret = getStringFromWasm0(arg0, arg1);
                    return ret;
                } finally {
                    wasm.__wbindgen_free(deferred0_0, deferred0_1, 1);
                }
            },
            __wbindgen_init_externref_table: function() {
                const table = wasm.__wbindgen_externrefs;
                table.set(0, undefined);
                table.set(1024, undefined);
                table.set(1025, null);
                table.set(1026, true);
                table.set(1027, false);
            },
        };
        return {
            __proto__: null,
            "./kibitz_bg.js": import0,
        };
    }

    function wasm_bindgen_6df97a1dd1869033___convert__closures_____invoke___wasm_bindgen_6df97a1dd1869033___JsValue__core_6a51abefd5362b2___result__Result_____wasm_bindgen_6df97a1dd1869033___JsError___true_(arg0, arg1, arg2) {
        const ret = wasm.wasm_bindgen_6df97a1dd1869033___convert__closures_____invoke___wasm_bindgen_6df97a1dd1869033___JsValue__core_6a51abefd5362b2___result__Result_____wasm_bindgen_6df97a1dd1869033___JsError___true_(arg0, arg1, arg2);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }

    function wasm_bindgen_6df97a1dd1869033___convert__closures_____invoke___js_sys_b821d389a5234f03___Function_fn_wasm_bindgen_6df97a1dd1869033___JsValue_____wasm_bindgen_6df97a1dd1869033___sys__Undefined___js_sys_b821d389a5234f03___Function_fn_wasm_bindgen_6df97a1dd1869033___JsValue_____wasm_bindgen_6df97a1dd1869033___sys__Undefined_______true_(arg0, arg1, arg2, arg3) {
        wasm.wasm_bindgen_6df97a1dd1869033___convert__closures_____invoke___js_sys_b821d389a5234f03___Function_fn_wasm_bindgen_6df97a1dd1869033___JsValue_____wasm_bindgen_6df97a1dd1869033___sys__Undefined___js_sys_b821d389a5234f03___Function_fn_wasm_bindgen_6df97a1dd1869033___JsValue_____wasm_bindgen_6df97a1dd1869033___sys__Undefined_______true_(arg0, arg1, arg2, arg3);
    }

    const BrainFinalization = (typeof FinalizationRegistry === 'undefined')
        ? { register: () => {}, unregister: () => {} }
        : new FinalizationRegistry(ptr => wasm.__wbg_brain_free(ptr, 1));

    function addToExternrefTable0(obj) {
        const idx = wasm.__externref_table_alloc();
        wasm.__wbindgen_externrefs.set(idx, obj);
        return idx;
    }

    const CLOSURE_DTORS = (typeof FinalizationRegistry === 'undefined')
        ? { register: () => {}, unregister: () => {} }
        : new FinalizationRegistry(state => wasm.__wbindgen_destroy_closure(state.a, state.b));

    function getArrayF32FromWasm0(ptr, len) {
        ptr = ptr >>> 0;
        return getFloat32ArrayMemory0().subarray(ptr / 4, ptr / 4 + len);
    }

    let cachedDataViewMemory0 = null;
    function getDataViewMemory0() {
        if (cachedDataViewMemory0 === null || cachedDataViewMemory0.buffer.detached === true || (cachedDataViewMemory0.buffer.detached === undefined && cachedDataViewMemory0.buffer !== wasm.memory.buffer)) {
            cachedDataViewMemory0 = new DataView(wasm.memory.buffer);
        }
        return cachedDataViewMemory0;
    }

    let cachedFloat32ArrayMemory0 = null;
    function getFloat32ArrayMemory0() {
        if (cachedFloat32ArrayMemory0 === null || cachedFloat32ArrayMemory0.byteLength === 0) {
            cachedFloat32ArrayMemory0 = new Float32Array(wasm.memory.buffer);
        }
        return cachedFloat32ArrayMemory0;
    }

    function getStringFromWasm0(ptr, len) {
        ptr = ptr >>> 0;
        if (len <= 12) {
            const mem = getUint8ArrayMemory0();
            const end = ptr + len;
            let str = '';
            let i = ptr;
            for (; i + 4 <= end; i += 4) {
                const a = mem[i], b = mem[i + 1], c = mem[i + 2], d = mem[i + 3];
                if ((a | b | c | d) > 0x7F) break;
                str += String.fromCharCode(a, b, c, d);
            }
            for (; i < end; i++) {
                if (mem[i] > 0x7F) break;
                str += String.fromCharCode(mem[i]);
            }
            if (i === end) return str;
        }
        return decodeText(getUint8ArrayMemory0().subarray(ptr, ptr + len));
    }

    let cachedUint8ArrayMemory0 = null;
    function getUint8ArrayMemory0() {
        if (cachedUint8ArrayMemory0 === null || cachedUint8ArrayMemory0.byteLength === 0) {
            cachedUint8ArrayMemory0 = new Uint8Array(wasm.memory.buffer);
        }
        return cachedUint8ArrayMemory0;
    }

    function handleError(f, args) {
        try {
            return f.apply(this, args);
        } catch (e) {
            const idx = addToExternrefTable0(e);
            wasm.__wbindgen_exn_store(idx);
            return null;
        }
    }

    function isLikeNone(x) {
        return x === undefined || x === null;
    }

    function makeMutClosure(arg0, arg1, f) {
        const state = { a: arg0, b: arg1, cnt: 1 };
        const real = (...args) => {

            // First up with a closure we increment the internal reference
            // count. This ensures that the Rust closure environment won't
            // be deallocated while we're invoking it.
            state.cnt++;
            const a = state.a;
            state.a = 0;
            try {
                return f(a, state.b, ...args);
            } finally {
                state.a = a;
                real._wbg_cb_unref();
            }
        };
        real._wbg_cb_unref = () => {
            if (--state.cnt === 0) {
                wasm.__wbindgen_destroy_closure(state.a, state.b);
                state.a = 0;
                CLOSURE_DTORS.unregister(state);
            }
        };
        CLOSURE_DTORS.register(real, state, state);
        return real;
    }

    function passStringToWasm0(arg, malloc, realloc) {
        if (realloc === undefined) {
            const buf = cachedTextEncoder.encode(arg);
            const ptr = malloc(buf.length, 1) >>> 0;
            getUint8ArrayMemory0().subarray(ptr, ptr + buf.length).set(buf);
            WASM_VECTOR_LEN = buf.length;
            return ptr;
        }

        let len = arg.length;
        let ptr = malloc(len, 1) >>> 0;

        const mem = getUint8ArrayMemory0();

        let offset = 0;

        for (; offset < len; offset++) {
            const code = arg.charCodeAt(offset);
            if (code > 0x7F) break;
            mem[ptr + offset] = code;
        }
        if (offset !== len) {
            if (offset !== 0) {
                arg = arg.slice(offset);
            }
            ptr = realloc(ptr, len, len = offset + arg.length * 3, 1) >>> 0;
            const view = getUint8ArrayMemory0().subarray(ptr + offset, ptr + len);
            const ret = cachedTextEncoder.encodeInto(arg, view);

            offset += ret.written;
            ptr = realloc(ptr, len, offset, 1) >>> 0;
        }

        WASM_VECTOR_LEN = offset;
        return ptr;
    }

    function takeFromExternrefTable0(idx) {
        const value = wasm.__wbindgen_externrefs.get(idx);
        wasm.__externref_table_dealloc(idx);
        return value;
    }

    let cachedTextDecoder = new TextDecoder('utf-8', { ignoreBOM: true });
    cachedTextDecoder.decode();
    function decodeText(bytes) {
        return cachedTextDecoder.decode(bytes);
    }

    const cachedTextEncoder = new TextEncoder();

    if (!('encodeInto' in cachedTextEncoder)) {
        cachedTextEncoder.encodeInto = function (arg, view) {
            const buf = cachedTextEncoder.encode(arg);
            view.set(buf);
            return {
                read: arg.length,
                written: buf.length
            };
        };
    }

    let WASM_VECTOR_LEN = 0;

    let wasmModule, wasmInstance, wasm;
    function __wbg_finalize_init(instance, module) {
        wasmInstance = instance;
        wasm = instance.exports;
        wasmModule = module;
        cachedDataViewMemory0 = null;
        cachedFloat32ArrayMemory0 = null;
        cachedUint8ArrayMemory0 = null;
        wasm.__wbindgen_start();
        return wasm;
    }

    async function __wbg_load(module, imports) {
        if (typeof Response === 'function' && module instanceof Response) {
            if (!module.ok) {
                throw new Error(`failed to fetch Wasm: ${module.status} ${module.statusText} fetching '${module.url}'`);
            }

            if (typeof WebAssembly.instantiateStreaming === 'function') {
                try {
                    return await WebAssembly.instantiateStreaming(module, imports);
                } catch (e) {
                    const validResponse = expectedResponseType(module.type);

                    if (validResponse && module.headers.get('Content-Type') !== 'application/wasm') {
                        console.warn("`WebAssembly.instantiateStreaming` failed because your server does not serve Wasm with `application/wasm` MIME type. Falling back to `WebAssembly.instantiate` which is slower. Original error:\n", e);

                    } else { throw e; }
                }
            }

            const bytes = await module.arrayBuffer();
            return await WebAssembly.instantiate(bytes, imports);
        } else {
            const instance = await WebAssembly.instantiate(module, imports);

            if (instance instanceof WebAssembly.Instance) {
                return { instance, module };
            } else {
                return instance;
            }
        }

        function expectedResponseType(type) {
            switch (type) {
                case 'basic': case 'cors': case 'default': return true;
            }
            return false;
        }
    }

    function initSync(module) {
        if (wasm !== undefined) return wasm;


        if (module !== undefined) {
            if (Object.getPrototypeOf(module) === Object.prototype) {
                ({module} = module)
            } else {
                console.warn('using deprecated parameters for `initSync()`; pass a single object instead')
            }
        }

        const imports = __wbg_get_imports();
        if (!(module instanceof WebAssembly.Module)) {
            module = new WebAssembly.Module(module);
        }
        const instance = new WebAssembly.Instance(module, imports);
        return __wbg_finalize_init(instance, module);
    }

    let __wbg_init_promise;
    async function __wbg_init(module_or_path) {
        if (wasm !== undefined) return wasm;
        if (__wbg_init_promise === undefined) {
            __wbg_init_promise = __wbg_init_once(module_or_path);
            __wbg_init_promise.catch(() => { __wbg_init_promise = undefined; });
        }
        return __wbg_init_promise;
    }

    async function __wbg_init_once(module_or_path) {

        if (module_or_path !== undefined) {
            if (Object.getPrototypeOf(module_or_path) === Object.prototype) {
                ({module_or_path} = module_or_path)
            } else {
                console.warn('using deprecated parameters for the initialization function; pass a single object instead')
            }
        }

        if (module_or_path === undefined && script_src !== undefined) {
            module_or_path = script_src.replace(/\.js$/, "_bg.wasm");
        }
        const imports = __wbg_get_imports();

        if (typeof module_or_path === 'string' || (typeof Request === 'function' && module_or_path instanceof Request) || (typeof URL === 'function' && module_or_path instanceof URL)) {
            module_or_path = fetch(module_or_path);
        }

        const { instance, module } = await __wbg_load(await module_or_path, imports);

        return __wbg_finalize_init(instance, module);
    }

    return Object.assign(__wbg_init, { initSync }, exports);
})({ __proto__: null });

// Runs the app in a worker of the page, and gets it what it asks for: engines, Maia, the games kept in this browser,
// other sites. Before this comes the app itself, as `wasm_bindgen`.
{
  // ---- what is kept, in the browser's own database

  const TABLES = ["settings", "games", "practice", "analyses"];
  const db = new Promise(done => {
    const r = indexedDB.open("kibitz", 1);
    r.onupgradeneeded = () => TABLES.forEach(t => r.result.createObjectStore(t));
    r.onsuccess = () => done(r.result);
    // Without a database everything works until the page is closed.
    r.onerror = () => { console.error("nothing can be kept in this browser:", r.error?.message); done(null); };
  });
  const ask = r => new Promise((yes, no) => { r.onsuccess = () => yes(r.result); r.onerror = () => no(r.error); });
  const unkept = new Map(), others = new BroadcastChannel("kibitz");

  async function read(table, key) {
    const d = await db;
    return d ? ask(d.transaction(table).objectStore(table).get(key)) : unkept.get(table + key);
  }
  async function write(table, key, value) {
    const d = await db;
    if (!d) return unkept.set(table + key, value);
    const t = d.transaction(table, "readwrite"), s = t.objectStore(table);
    t.onabort = () => console.error("could not be kept:", table, key, t.error?.message);
    if (value == null) s.delete(key);
    else s.put(value, key);
  }
  /** Everything but the analyses, which are big and read when needed. */
  async function kept() {
    const d = await db, out = [];
    for (const t of d ? TABLES.slice(0, 3) : []) {
      const s = d.transaction(t).objectStore(t);
      const [k, v] = await Promise.all([ask(s.getAllKeys()), ask(s.getAll())]);
      k.forEach((x, i) => out.push([t, x, v[i]]));
    }
    return JSON.stringify(out);
  }

  // ---- helpers: workers the page starts for us, each on a direct line, stopped when nobody has asked for a minute

  const REST = 60000, running = new Map();
  let ids = 0;

  class Helper {
    constructor(kind, hear, died) {
      const { port1, port2 } = new MessageChannel();
      this.id = ++ids;
      this.port = port1;
      port1.onmessage = e => hear(e.data);
      this.died = died;
      running.set(this.id, this);
      postMessage({ start: kind, id: this.id, port: port2 }, [port2]);
    }
    say(m, give) {
      this.port.postMessage(m, give || []);
    }
    stop() {
      clearTimeout(this.timer);
      if (running.delete(this.id)) postMessage({ stop: this.id });
      this.port.close();
    }
    rest(then) {
      clearTimeout(this.timer);
      this.timer = setTimeout(() => { this.stop(); then(); }, REST);
    }
  }

  class Engine {
    busy = Promise.resolve();
    start() {
      this.multipv = 1;
      this.w = new Helper("engine", l => this.hear(String(l)), why => { this.w = null; this.no?.(new Error("the engine stopped: " + why)); });
      return this.until("readyok", ["uci", "setoption name Hash value 32", "isready"]);
    }
    hear(l) {
      if (this.end && l.startsWith(this.end)) {
        this.end = null;
        this.yes(Object.values(this.info).join("\n"));
      } else if (l.startsWith("info") && l.includes(" pv ") && !l.includes("bound")) this.info[/ multipv (\d+)/.exec(l)?.[1] || 1] = l;
    }
    until(end, say) {
      this.info = {};
      return new Promise((yes, no) => {
        Object.assign(this, { yes, no, end });
        for (const s of say) this.w.say(s);
      });
    }
    /** One search after the other, also when somebody no longer waits for the last one. */
    search(fen, go, multipv) {
      return (this.busy = this.busy.catch(() => {}).then(async () => {
        if (!this.w) await this.start();
        clearTimeout(this.w.timer);
        const set = multipv === this.multipv ? [] : ["setoption name MultiPV value " + multipv];
        this.multipv = multipv;
        const r = await this.until("bestmove", [...set, "position fen " + fen, go]);
        this.w?.rest(() => (this.w = null));
        return r;
      }));
    }
  }

  const engines = Array.from({ length: Math.max(2, Math.min(6, Math.floor((navigator.hardwareConcurrency || 4) / 3))) }, () => new Engine());

  let maia = null, asked = 0;
  const answers = new Map();
  /** Resolves to nothing when Maia cannot be had. The next page load tries again. */
  const network = () => (maia ??= new Promise(done => {
    const off = why => {
      if (why) console.error("Maia stopped:", why);
      for (const a of answers.values()) a(null);
      answers.clear();
      done(null);
    };
    const w = new Helper("maia", m => {
      if (m.ready != null) return m.ready ? done(w) : (w.stop(), off());
      answers.get(m.n)?.(m.out || null);
      answers.delete(m.n);
      if (!answers.size) w.rest(() => (maia = null));
    }, off);
  }));

  // ---- what the app asks for

  globalThis.host = {
    search: (slot, fen, go, multipv) => engines[slot].search(fen, go, multipv),
    async maia(board, elo) {
      const w = await network();
      if (!w) return null;
      clearTimeout(w.timer);
      return new Promise(done => {
        answers.set(++asked, done);
        w.say({ n: asked, board, elo }, [board.buffer]);
      });
    },
    async fetch(url, accept) {
      // A page is not told why another site did not answer.
      const r = await fetch(url, { headers: { Accept: accept }, signal: AbortSignal.timeout(25000) }).catch(() => { throw new Error(navigator.onLine ? "the site did not answer, or does not have that" : "no connection"); });
      return { status: r.status, text: await r.text() };
    },
    read,
    write(table, key, value) {
      write(table, key, value).catch(e => console.error("could not be kept:", table, key, e?.message));
      if (table !== "analyses") others.postMessage([table, key, value]);
    },
    broke: why => postMessage({ broke: why }),
  };

  let ready;
  const app = new Promise(done => (ready = done)), gone = new Set();

  addEventListener("message", async ({ data: m }) => {
    if ("wasm" in m) {
      await wasm_bindgen({ module_or_path: m.wasm });
      const b = new wasm_bindgen.Brain(await kept(), engines.length);
      others.onmessage = e => b.heard(...e.data);
      return ready(b);
    }
    if (m.died) {
      const w = running.get(m.died);
      running.delete(m.died);
      return w?.died(m.why);
    }
    if (m.stop) return gone.add(m.n);
    try {
      const b = await app;
      if (m.follow != null) {
        await b.listen(m.follow, s => { if (!gone.has(m.n)) postMessage({ n: m.n, event: s }); return !gone.has(m.n); });
        gone.delete(m.n);
        return postMessage({ n: m.n });
      }
      // Whoever gets games will want them reviewed.
      if (/^(sync|add|explore)$|review$/.test(m.path)) network();
      if (m.path.endsWith("review")) navigator.storage?.persist?.();
      postMessage({ n: m.n, text: await b.call(m.method, m.path, m.body ?? undefined) });
    } catch (e) {
      postMessage({ n: m.n, error: typeof e === "string" ? e : e?.message || "something broke while working on that" });
    }
  });
}

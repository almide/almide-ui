#!/usr/bin/env python3
"""Single source of truth for the host ABI (docs/abi.md §4).

Writes, for every namespace:
  * the Almide binding module (both @extern spellings),
  * abi/manifest.json — the list every host is checked against by
    tests/abi_conformance.mjs (JS host) and tests/abi_conformance.sh (Rust).

Run: python3 tools/gen_bindings.py
"""
import json
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

I, F, U = "Int", "Float", "Unit"

NAMESPACES = {
    # namespace: (output .almd, rust module path, [(name, [(param, type)], ret)])
    "gpu": ("snaidhm/src/gpu.almd", "crate::gpu", [
        ("surface_format", [], I),
        ("create_shader", [("src_ptr", I), ("src_len", I)], I),
        ("create_render_pipeline", [("shader", I), ("vs_ptr", I), ("vs_len", I), ("fs_ptr", I), ("fs_len", I), ("format", I), ("blend", I)], I),
        ("create_buffer", [("size", I), ("usage", I)], I),
        ("write_buffer", [("buffer", I), ("offset", I), ("ptr", I), ("len", I)], U),
        ("create_texture", [("width", I), ("height", I), ("format", I), ("usage", I)], I),
        ("write_texture", [("texture", I), ("x", I), ("y", I), ("width", I), ("height", I), ("ptr", I), ("len", I), ("bytes_per_row", I)], U),
        ("create_sampler", [("filter", I)], I),
        ("bind_begin", [], U),
        ("bind_buffer", [("binding", I), ("buffer", I)], U),
        ("bind_texture", [("binding", I), ("texture", I)], U),
        ("bind_sampler", [("binding", I), ("sampler", I)], U),
        ("bind_create", [("pipeline", I), ("group", I)], I),
        ("frame_begin", [], I),
        ("target_width", [("target", I)], I),
        ("target_height", [("target", I)], I),
        ("pass_begin", [("target", I), ("load", I), ("r", F), ("g", F), ("b", F), ("a", F)], I),
        ("pass_pipeline", [("pass", I), ("pipeline", I)], U),
        ("pass_bind", [("pass", I), ("index", I), ("group", I)], U),
        ("pass_scissor", [("pass", I), ("x", I), ("y", I), ("width", I), ("height", I)], U),
        ("pass_draw", [("pass", I), ("vertices", I), ("instances", I), ("first_vertex", I), ("first_instance", I)], U),
        ("pass_end", [("pass", I)], U),
        ("frame_submit", [], U),
        ("release", [("handle", I)], U),
        ("external_texture", [("context_id", I)], I),
    ]),
    "sys": ("almide_ui/src/host/sys.almd", "crate::sys", [
        ("abi_version", [], I),
        ("run", [], U),
        ("request_frame", [], U),
        ("request_frame_after", [("ms", F)], U),
        ("now_ms", [], F),
        ("log", [("ptr", I), ("len", I)], U),
        ("event_len", [], I),
        ("event_read", [("ptr", I), ("len", I)], I),
        ("platform", [], I),
        ("set_cursor", [("kind", I)], U),
        ("set_title", [("ptr", I), ("len", I)], U),
        ("open_url", [("ptr", I), ("len", I)], U),
        ("asset_len", [("name_ptr", I), ("name_len", I)], I),
        ("asset_read", [("name_ptr", I), ("name_len", I), ("dst_ptr", I), ("dst_len", I)], I),
        ("exit", [("code", I)], U),
        ("launch_len", [], I),
        ("launch_read", [("ptr", I), ("len", I)], I),
        ("set_location", [("ptr", I), ("len", I)], U),
        # the text that goes with a script step's answer (event 13, §2.3)
        ("script_note", [("ptr", I), ("len", I)], U),
        # how a host that cannot wait for a key's answer answers it (§2.2)
        ("key_answers", [("ptr", I), ("len", I)], U),
        # how a host that cannot wait answers other events, by where they are (§2.2)
        ("event_answers", [("ptr", I), ("len", I)], U),
        # the words a host shows when the app cannot show them itself (§4.1)
        ("host_texts", [("ptr", I), ("len", I)], U),
    ]),
    "text_input": ("almide_ui/src/host/text_input.almd", "crate::text_input", [
        ("ime_begin", [("x", F), ("y", F), ("w", F), ("h", F)], U),
        ("ime_update", [("x", F), ("y", F), ("w", F), ("h", F)], U),
        ("ime_end", [], U),
    ]),
    "a11y": ("almide_ui/src/host/a11y.almd", "crate::a11y", [
        ("a11y_active", [], I),
        ("a11y_begin", [], U),
        ("a11y_node", [("id", I), ("parent", I), ("role", I), ("x", F), ("y", F), ("w", F), ("h", F), ("flags", I), ("label_ptr", I), ("label_len", I)], U),
        ("a11y_value", [("id", I), ("ptr", I), ("len", I)], U),
        ("a11y_announce", [("level", I), ("ptr", I), ("len", I)], U),
        ("a11y_commit", [("focus_id", I)], U),
    ]),
    "clipboard": ("almide_ui/src/host/clipboard.almd", "crate::clipboard", [
        ("clipboard_write", [("ptr", I), ("len", I)], U),
        ("clipboard_paste", [], I),
    ]),
    "storage": ("almide_ui/src/host/storage.almd", "crate::storage", [
        ("storage_len", [("key_ptr", I), ("key_len", I)], I),
        ("storage_read", [("key_ptr", I), ("key_len", I), ("dst_ptr", I), ("dst_len", I)], I),
        ("storage_write", [("key_ptr", I), ("key_len", I), ("ptr", I), ("len", I)], U),
        ("storage_remove", [("key_ptr", I), ("key_len", I)], U),
        ("secret_len", [("key_ptr", I), ("key_len", I)], I),
        ("secret_read", [("key_ptr", I), ("key_len", I), ("dst_ptr", I), ("dst_len", I)], I),
        ("secret_write", [("key_ptr", I), ("key_len", I), ("ptr", I), ("len", I)], U),
        ("secret_remove", [("key_ptr", I), ("key_len", I)], U),
    ]),
    "net": ("almide_ui/src/host/net.almd", "crate::net", [
        ("http_begin", [("method_ptr", I), ("method_len", I), ("url_ptr", I), ("url_len", I)], I),
        ("http_header", [("id", I), ("name_ptr", I), ("name_len", I), ("value_ptr", I), ("value_len", I)], U),
        ("http_send", [("id", I), ("body_ptr", I), ("body_len", I)], U),
        ("http_cancel", [("id", I)], U),
    ]),
    # App-specific: the playground's compiler service (apps/playground/docs/runner.md).
    "runner": ("apps/playground/src/host/runner.almd", "crate::runner", [
        ("runner_version_len", [], I),
        ("runner_version_read", [("ptr", I), ("len", I)], I),
        ("runner_check", [("files_ptr", I), ("files_len", I), ("entry_ptr", I), ("entry_len", I)], I),
        # timeout_ms: compiling, and again running, is stopped after it (0: no
        # limit); hang_ms: a GUI program silent this long is reported (104).
        # data: {name: content} of the files the program can read; stdin: its input
        ("runner_run", [("files_ptr", I), ("files_len", I), ("entry_ptr", I), ("entry_len", I), ("data_ptr", I), ("data_len", I), ("stdin_ptr", I), ("stdin_len", I), ("timeout_ms", I), ("hang_ms", I)], I),
        ("runner_rust", [("files_ptr", I), ("files_len", I), ("entry_ptr", I), ("entry_len", I)], I),
        ("runner_ast", [("src_ptr", I), ("src_len", I)], I),
        ("runner_stop", [("id", I)], U),
        # User GUI programs (docs/abi.md §5): place the program window (returns
        # the texture to draw natively, 0 on the web where a canvas overlays
        # the rect), forward input to it, read its IME caret.
        ("runner_gui_place", [("x", F), ("y", F), ("w", F), ("h", F), ("scale", F)], I),
        ("runner_gui_event", [("kind", I), ("a", I), ("b", I), ("x", F), ("y", F), ("z", F), ("w", F)], I),
        ("runner_gui_text", [("kind", I), ("ptr", I), ("len", I), ("cursor", I)], I),
        ("runner_gui_ime", [("i", I)], F),
    ]),
    "file": ("almide_ui/src/host/file.almd", "crate::file", [
        ("file_open", [("kind", I), ("accept_ptr", I), ("accept_len", I)], I),
        ("file_save", [("name_ptr", I), ("name_len", I), ("ptr", I), ("len", I)], I),
    ]),
}

HEADER = """// {ns} host bindings — docs/abi.md §4.
//
// Generated by tools/gen_bindings.py; edit the table there, not this file.
// Only Int and Float cross the boundary. A byte range is an ffi.Region
// (ADR-0031): on wasm it crosses as the (ptr, len) pair of the table, the
// length the runtime holds; natively it goes through the package's
// <pkg>_abi.rs adapter, which hands the same pair to the host module.
"""

# The wire table above keeps every byte range as a (x_ptr, x_len) pair: that is
# what crosses on wasm (ADR-0031 D3), what the hosts implement and what
# abi/manifest.json records. The Almide binding takes one Region per pair.
R = "Region"


def region_params(params):
    """The binding's params: each (x_ptr, x_len) pair folded into `x: Region`
    (`data` when the pair is a bare (ptr, len)). Returns [(name, type, wire)]
    with `wire` the pair's names, or None for a plain param."""
    out, i = [], 0
    while i < len(params):
        p, t = params[i]
        if p.endswith("ptr") and i + 1 < len(params) and params[i + 1][0].endswith("len"):
            name = p[:-4] if p.endswith("_ptr") else "data"
            out.append((name, R, (p, params[i + 1][0])))
            i += 2
        else:
            out.append((p, t, None))
            i += 1
    return out


def package_of(path):
    """(native adapter file, its crate module) for a binding's package."""
    if path.startswith("apps/playground/"):
        return "apps/playground/native/playground_abi.rs", "playground_abi"
    pkg = path.split("/")[0]
    return f"{pkg}/native/{pkg}_abi.rs", f"{pkg}_abi"


ADAPTER_HEADER = """// Native side of the Region bindings (ADR-0031): an Almide binding's
// @extern(rust) leg passes each Region as its (ptr, len) pair, the pair the
// wasm leg crosses with; each fn hands it on to the host module.
//
// Generated by tools/gen_bindings.py from the ABI table; do not edit.

#![allow(dead_code)]
"""

GPU_CONSTS = """
// ── Formats ──
let FORMAT_BGRA8 = 1
let FORMAT_RGBA8 = 2
let FORMAT_R8 = 3

// ── Buffer usage ──
let BUF_COPY_DST = 8
let BUF_UNIFORM = 64
let BUF_STORAGE = 128

// ── Texture usage ──
let TEX_COPY_SRC = 1
let TEX_COPY_DST = 2
let TEX_BINDING = 4
let TEX_RENDER = 16

// ── Misc enums ──
let BLEND_NONE = 0
let BLEND_PREMUL = 1
let FILTER_NEAREST = 0
let FILTER_LINEAR = 1
let LOAD_CLEAR = 0
let LOAD_KEEP = 1
"""


# Namespaces a user GUI program (wasm, run by the native playground) may
# import. "host" ones forward to the app's own Rust modules with the guest's
# byte ranges copied out; "sandbox" ones go to apps/playground/native/guest.rs.
GUEST_HOST = ["gpu", "clipboard"]
GUEST_SANDBOX = ["sys", "text_input", "a11y", "storage", "net", "file"]
RS = {I: "i64", F: "f64"}


def guest_shim():
    out = ["""// Imports for user GUI programs run by the native playground (wasmi).
//
// Generated by tools/gen_bindings.py from the ABI table; do not edit.
// gpu / clipboard forward to the host modules (guest byte ranges are copied
// into host memory first); the rest go to the sandbox in guest.rs.

#![allow(clippy::too_many_arguments, unused_variables)]

use wasmi::{Caller, Linker};
use crate::guest::{Guest, guest_bytes};

pub fn link(linker: &mut Linker<Guest>) -> Result<(), wasmi::Error> {"""]
    for ns in GUEST_HOST + GUEST_SANDBOX:
        _, rust_mod, fns = NAMESPACES[ns]
        for name, params, ret in fns:
            # A byte range is an ffi.Region in the binding, which a wasm32
            # import receives as two i32 (base, len): widen them to the
            # i64 the host side takes.
            pair = set()
            for i, (p, t) in enumerate(params):
                if p.endswith("ptr") and i + 1 < len(params) and params[i + 1][0].endswith("len"):
                    pair.update([p, params[i + 1][0]])
            args = ", ".join(f"{p}: i32" if p in pair else f"{p}: {RS[t]}" for p, t in params)
            sig = f"|mut c: Caller<'_, Guest>{', ' if args else ''}{args}|"
            widen = "".join(f"let {p} = {p} as u32 as i64; " for p, _ in params if p in pair)
            rt = "" if ret == U else f" -> {RS[ret]}"
            if name == "external_texture":
                # a program may not sample other contexts (the playground's own)
                out.append(f'    linker.func_wrap("{ns}", "{name}", {sig}{rt} {{ 0 }})?;')
            elif ns in GUEST_HOST:
                # (x_ptr, x_len) pairs are guest ranges: copy them out.
                pre, call_args = [], []
                names = [p for p, _ in params]
                skip = set()
                for i, (p, t) in enumerate(params):
                    if p in skip:
                        continue
                    if p.endswith("ptr") and i + 1 < len(params) and params[i + 1][0].endswith("len"):
                        ln = params[i + 1][0]
                        pre.append(f"let {p}_buf = guest_bytes(&c, {p}, {ln});")
                        call_args += [f"{p}_buf.as_ptr() as i64", f"{p}_buf.len() as i64"]
                        skip.add(ln)
                    else:
                        call_args.append(p)
                body = " ".join(pre) + f" {rust_mod}::{name}({', '.join(call_args)})"
                out.append(f'    linker.func_wrap("{ns}", "{name}", {sig}{rt} {{ let _ = &mut c; {widen}{body} }})?;')
            else:
                call = ", ".join(["&mut c"] + [p for p, _ in params])
                out.append(f'    linker.func_wrap("{ns}", "{name}", {sig}{rt} {{ {widen}crate::guest::{ns}_{name}({call}) }})?;')
    out.append("    Ok(())\n}\n")
    path = os.path.join(ROOT, "apps/playground/native/guest_abi.rs")
    with open(path, "w") as f:
        f.write("\n".join(out))


def adapter_fn(rust_mod, name, bparams, ret):
    sig = ", ".join(f"{p}_ptr: *mut u8, {p}_len: usize" if t == R else f"{p}: {RS[t]}" for p, t, _ in bparams)
    rt = "" if ret == U else f" -> {RS[ret]}"
    args = ", ".join(f"{p}_ptr as i64, {p}_len as i64" if t == R else p for p, t, _ in bparams)
    return f"pub fn {name}({sig}){rt} {{\n    {rust_mod}::{name}({args})\n}}\n"


def main():
    manifest = {}
    adapters = {}
    for ns, (path, rust_mod, fns) in NAMESPACES.items():
        lines = [HEADER.format(ns=ns)]
        if any(t == R for _, ps, _ in fns for _, t, _ in region_params(ps)):
            lines.append("import ffi\n")
        if ns == "gpu":
            lines.append(GPU_CONSTS)
        adapter_path, adapter_mod = package_of(path)
        for name, params, ret in fns:
            bparams = region_params(params)
            sig = ", ".join(f"{p}: {t}" for p, t, _ in bparams)
            native = rust_mod
            if any(t == R for _, t, _ in bparams):
                native = f"crate::{adapter_mod}"
                adapters.setdefault(adapter_path, []).append(adapter_fn(rust_mod, name, bparams, ret))
            lines.append(f'@extern(wasm, "{ns}", "{name}")')
            lines.append(f'@extern(rust, "{native}", "{name}")')
            lines.append(f"fn {name}({sig}) -> {ret} = _")
            lines.append("")
        full = os.path.join(ROOT, path)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "w") as f:
            f.write("\n".join(lines))
        manifest[ns] = [{"name": n, "params": [t for _, t in p], "ret": r} for n, p, r in fns]
    for adapter_path, fns in adapters.items():
        with open(os.path.join(ROOT, adapter_path), "w") as f:
            f.write(ADAPTER_HEADER + "\n" + "\n".join(fns))
    guest_shim()
    os.makedirs(os.path.join(ROOT, "abi"), exist_ok=True)
    with open(os.path.join(ROOT, "abi", "manifest.json"), "w") as f:
        json.dump(manifest, f, indent=1)
        f.write("\n")


if __name__ == "__main__":
    main()

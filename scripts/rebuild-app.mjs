#!/usr/bin/env node
// Rebuilds Nodevan and relaunches the app you actually run.
//
//   npm run app                 # tests -> build -> bundle -> replace install -> relaunch
//   npm run app -- --skip-tests # just build and relaunch
//   npm run app -- --install    # also create /Applications/Nodevan.app
//
// The menu-bar app runs from the release bundle
// (src-tauri/target/release/bundle/macos/Nodevan.app). When a copy is installed
// elsewhere (e.g. /Applications) it is replaced too, so the installed and the
// launched app never diverge.
import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdir, rm } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { dirname, resolve } from "node:path";

const APP_NAME = "Nodevan.app";
const APP_ID = "Nodevan";
const BUNDLE = "src-tauri/target/release/bundle/macos/Nodevan.app";
const APPLICATIONS = "/Applications";

// Resolved lazily: Vitest rewrites `import.meta.url` to a non-file URL, so this
// must not run at import time.
function projectRoot() {
    return resolve(fileURLToPath(new URL("..", import.meta.url)));
}

export function parseArgs(argv) {
    const options = {
        tests: true,
        debug: false,
        install: "auto",
        launch: true,
        help: false,
    };
    for (const arg of argv) {
        if (arg === "--skip-tests") options.tests = false;
        else if (arg === "--debug") options.debug = true;
        else if (arg === "--install") options.install = APPLICATIONS;
        else if (arg.startsWith("--install=")) options.install = arg.slice("--install=".length) || APPLICATIONS;
        else if (arg === "--no-install") options.install = "never";
        else if (arg === "--no-launch") options.launch = false;
        else if (arg === "-h" || arg === "--help") options.help = true;
        else throw new Error(`Unknown option: ${arg}`);
    }
    return options;
}

// "auto" replaces an existing installed copy and otherwise leaves the bundle as
// the app to launch; a path installs there unconditionally.
export function installTarget({ install, applications = APPLICATIONS, exists = existsSync }) {
    if (install === "never") return null;
    if (install === "auto") {
        const installed = `${applications}/${APP_NAME}`;
        return exists(installed) ? installed : null;
    }
    return `${install}/${APP_NAME}`;
}

export function help() {
    return [
        "Usage: npm run app -- [options]",
        "",
        "  Quits the running app, runs the test suites, builds the release bundle,",
        "  replaces the installed copy if there is one, and relaunches the app.",
        "",
        "  --skip-tests        skip `npm test` and `cargo test`",
        "  --debug             build a debug bundle instead of release",
        "  --install[=DIR]     also install into DIR (default /Applications)",
        "  --no-install        never touch an installed copy",
        "  --no-launch         build only; do not reopen the app",
        "  -h, --help          show this message",
    ].join("\n");
}

const STEP = "\x1b[1;35m▸\x1b[0m";

function log(message) {
    console.log(`${STEP} ${message}`);
}

function run(command, args, { cwd = projectRoot() } = {}) {
    log([command, ...args].join(" "));
    const result = spawnSync(command, args, { cwd, stdio: "inherit", env: process.env });
    if (result.error) throw new Error(`${command} failed to start: ${result.error.message}`);
    if (result.status !== 0) throw new Error(`${command} exited with code ${result.status}`);
}

function runningPid() {
    const result = spawnSync("pgrep", ["-f", `${APP_NAME}/Contents/MacOS/nodevan`], {
        stdio: ["ignore", "pipe", "ignore"],
    });
    const pid = Number(result.stdout?.toString().trim().split("\n")[0]);
    return Number.isInteger(pid) && pid > 0 ? pid : null;
}

async function quitApp() {
    const pid = runningPid();
    if (!pid) {
        log("App not running.");
        return;
    }
    log(`Quitting ${APP_ID} (pid ${pid}).`);
    // Sidecars (Caddy, Mailpit) live inside the bundle, so the app must be gone
    // before its files are replaced.
    spawnSync("osascript", ["-e", `quit app "${APP_ID}"`], { stdio: "ignore" });
    spawnSync("pkill", ["-TERM", "-f", `${APP_NAME}/Contents/MacOS/nodevan`], { stdio: "ignore" });
    for (let attempt = 0; attempt < 40; attempt += 1) {
        if (!runningPid()) return;
        await new Promise((done) => setTimeout(done, 250));
    }
    throw new Error(`${APP_ID} did not exit — quit it and run again.`);
}

async function install(bundlePath, target) {
    log(`Installing to ${target}.`);
    await mkdir(dirname(target), { recursive: true });
    // The .app contains running helpers (Caddy, Mailpit); the async rm retries
    // while they release their files.
    await rm(target, { recursive: true, force: true, maxRetries: 5 }).catch((err) => {
        throw new Error(`Could not remove ${target}: ${err.message}. Quit ${APP_ID} and retry, or pass --no-install.`);
    });
    run("ditto", [bundlePath, target]);
}

export async function main(argv = process.argv.slice(2)) {
    const options = parseArgs(argv);
    if (options.help) {
        console.log(help());
        return 0;
    }

    const root = projectRoot();
    const bundlePath = `${root}/${BUNDLE}`;

    if (options.tests) {
        run("npm", ["test"]);
        run("cargo", ["fmt"], { cwd: `${root}/src-tauri` });
        run("cargo", ["test"], { cwd: `${root}/src-tauri` });
    } else {
        log("Skipping tests.");
    }

    // Quit only once the code is verified: a failing test should leave the app
    // running. The bundle cannot be replaced while it is in use.
    await quitApp();

    run("npm", ["run", "build"]);
    const buildArgs = ["run", "tauri", "--", "build", "--bundles", "app"];
    if (options.debug) buildArgs.push("--debug");
    run("npm", buildArgs);

    const built = options.debug ? `${root}/${BUNDLE.replace("release", "debug")}` : bundlePath;
    if (!existsSync(built)) throw new Error(`Expected bundle at ${built}`);

    const target = installTarget({ install: options.install });
    let launchPath = built;
    if (target) {
        await install(built, target);
        launchPath = target;
    } else {
        log("No installed copy found — launching the bundle (use --install to copy it to /Applications).");
    }

    if (options.launch) {
        log(`Opening ${launchPath}.`);
        run("open", [launchPath]);
    } else {
        log(`Built ${launchPath}.`);
    }
    return 0;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
    main().then(
        (code) => process.exit(code),
        (err) => {
            console.error(`\n✗ ${err.message}`);
            process.exit(1);
        },
    );
}

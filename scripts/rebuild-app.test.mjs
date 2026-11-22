import { describe, expect, it } from "vitest";

import { installTarget, parseArgs } from "./rebuild-app.mjs";

describe("rebuild-app options", () => {
    it("defaults to tests, release build, auto install and relaunch", () => {
        expect(parseArgs([])).toEqual({
            tests: true,
            debug: false,
            install: "auto",
            launch: true,
            help: false,
        });
    });

    it("honours the documented flags", () => {
        expect(parseArgs(["--skip-tests", "--debug", "--no-install", "--no-launch"])).toEqual({
            tests: false,
            debug: true,
            install: "never",
            launch: false,
            help: false,
        });
        expect(parseArgs(["--install"]).install).toBe("/Applications");
        expect(parseArgs(["--install=/Volumes/Apps"]).install).toBe("/Volumes/Apps");
        expect(parseArgs(["-h"]).help).toBe(true);
    });

    it("rejects unknown flags instead of silently ignoring them", () => {
        expect(() => parseArgs(["--skip-test"])).toThrow("Unknown option: --skip-test");
    });

    it("only replaces an installed copy that already exists", () => {
        const exists = (path) => path === "/Applications/Nodevan.app";
        expect(installTarget({ install: "auto", exists })).toBe("/Applications/Nodevan.app");
        expect(installTarget({ install: "auto", exists: () => false })).toBeNull();
    });

    it("installs on request and never touches /Applications otherwise", () => {
        expect(installTarget({ install: "never", exists: () => true })).toBeNull();
        expect(installTarget({ install: "/Volumes/Apps", exists: () => false })).toBe("/Volumes/Apps/Nodevan.app");
    });
});

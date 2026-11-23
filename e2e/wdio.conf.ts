import { createServer, type Server } from 'node:http';
import {
    existsSync,
    mkdirSync,
    readFileSync,
    unlinkSync,
    writeFileSync,
} from 'node:fs';
import path from 'node:path';
import { createTauriCapabilities } from '@wdio/tauri-service';

const repositoryRoot = process.cwd();
const isWindows = process.platform === 'win32';
const cargoTargetDirectory =
    process.env['CARGO_TARGET_DIR'] ??
    (isWindows
        ? path.join(path.parse(repositoryRoot).root, 'sim-tgt')
        : path.join(repositoryRoot, 'src-tauri', 'target'));
const binaryName = isWindows ? 'sim-telemetry.exe' : 'sim-telemetry';
const appBinaryPath = path.join(cargoTargetDirectory, 'debug', binaryName);
const artifactDirectory = path.join(repositoryRoot, 'e2e-artifacts');
const restartedAppPidPath = path.join(artifactDirectory, 'restarted-app.pid');

let apiServer: Server | undefined;

export const config: WebdriverIO.Config = {
    runner: 'local',
    specs: ['./specs/**/*.e2e.ts'],
    maxInstances: 1,
    capabilities: [
        createTauriCapabilities(appBinaryPath, {
            driverProvider: 'embedded',
        }),
    ],
    services: [
        [
            '@wdio/tauri-service',
            {
                appBinaryPath,
                driverProvider: 'embedded',
                captureBackendLogs: true,
                captureFrontendLogs: true,
                restoreMocks: true,
            },
        ],
    ],
    framework: 'mocha',
    reporters: ['spec'],
    logLevel: 'info',
    outputDir: path.join(artifactDirectory, 'logs'),
    waitforTimeout: 15000,
    connectionRetryTimeout: 90000,
    connectionRetryCount: 0,
    mochaOpts: {
        ui: 'bdd',
        timeout: 60000,
    },
    onPrepare: async () => {
        mkdirSync(artifactDirectory, { recursive: true });
        apiServer = createServer((request, response) => {
            const origin = request.headers.origin ?? 'http://tauri.localhost';
            response.setHeader('Access-Control-Allow-Origin', origin);
            response.setHeader('Access-Control-Allow-Credentials', 'true');
            response.setHeader('Access-Control-Allow-Headers', 'content-type');

            if (request.method === 'OPTIONS') {
                response.writeHead(204);
                response.end();
                return;
            }

            if (request.method === 'GET' && request.url === '/api/auth/me') {
                response.writeHead(401, { 'Content-Type': 'application/json' });
                response.end(JSON.stringify({ message: 'E2E guest session' }));
                return;
            }

            response.writeHead(501, { 'Content-Type': 'application/json' });
            response.end(
                JSON.stringify({
                    message: `Unexpected E2E API request: ${request.method} ${request.url}`,
                }),
            );
        });

        await new Promise<void>((resolve, reject) => {
            apiServer?.once('error', reject);
            apiServer?.listen(31415, '127.0.0.1', resolve);
        });
    },
    onComplete: async () => {
        await new Promise<void>((resolve) => {
            if (!apiServer) {
                resolve();
                return;
            }
            apiServer.close(() => resolve());
        });

        if (existsSync(restartedAppPidPath)) {
            const processId = Number(readFileSync(restartedAppPidPath, 'utf8'));
            if (Number.isInteger(processId)) {
                try {
                    process.kill(processId);
                } catch {
                    // the replacement application may already have exited
                }
            }
            unlinkSync(restartedAppPidPath);
        }
    },
    afterTest: async (test, _context, result) => {
        if (!result.error) {
            return;
        }

        const safeName = test.title.replace(/[^a-z0-9]+/gi, '-').toLowerCase();
        const failureDirectory = path.join(artifactDirectory, 'failures');
        mkdirSync(failureDirectory, { recursive: true });
        try {
            await browser.saveScreenshot(
                path.join(failureDirectory, `${safeName}.png`),
            );
            writeFileSync(
                path.join(failureDirectory, `${safeName}.html`),
                await browser.getPageSource(),
            );
        } catch {
            // a process-restart failure may invalidate the old WebDriver session
        }
    },
};

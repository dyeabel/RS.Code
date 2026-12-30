// What package-windows puts in the Windows package for the command line and Explorer, from the VS Code tree and port/.
import { cpSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { vscodeSrc } from '../lib/vscode-src.ts';
import { FILE_ASSOCIATIONS } from './file-associations.ts';

/** gulpfile.vscode.ts on win32: `bin\<applicationName>.cmd` and, for Git Bash and WSL, `bin\<applicationName>`. They run
 * the binary as Electron (cli.rs takes the CLI part). RS.Code: beside them the portable copy's rscode-register. */
export function writeLaunchers(out: string, product: Record<string, any>) {
	const name = product.applicationName;
	const bin = join(out, 'bin');
	mkdirSync(bin, { recursive: true });
	const script = (file: string) => readFileSync(join(vscodeSrc, 'resources/win32/bin', file), 'utf8').replaceAll('@@NAME@@', name).replace(/\r?\n/g, '\n');
	writeFileSync(join(bin, `${name}.cmd`), script('code.cmd').replaceAll('\n', '\r\n'));
	writeFileSync(join(bin, name), script('code.sh')
		// Only the Remote - WSL extension reads it, and a new one each build would make every portable update download `bin`
		// and `resources` again (portable-parts).
		.replaceAll('@@COMMIT@@', '')
		.replaceAll('@@APPNAME@@', name)
		.replaceAll('@@SERVERDATAFOLDER@@', product.serverDataFolderName ?? '.vscode-remote')
		.replaceAll('@@QUALITY@@', product.quality));
	for (const file of ['rscode-register.cmd', 'rscode-register.ps1']) {
		cpSync(join(import.meta.dir, file), join(bin, file));
	}
}

/** The document icons code.iss and rscode-register.ps1 name, and the list the latter reads. */
export function writeFileIcons(app: string) {
	const icons = join(app, 'resources/win32');
	cpSync(join(import.meta.dir, '../../icons/win32'), icons, { recursive: true });
	writeFileSync(join(icons, 'file-associations.json'), JSON.stringify(FILE_ASSOCIATIONS));
}

import { expect, test } from 'bun:test';
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import {
	BMP_ICON_SIZES,
	FILE_ASSOCIATIONS,
	FILE_ICONS,
	MAX_ICO_BYTES,
	parseIcoDirectory,
	PNG_ICON_SIZES,
	WIN32_ICON_SIZES,
} from './file-associations.ts';
import { writeFileIcons, writeLaunchers } from './launchers.ts';

const repoRoot = join(import.meta.dir, '../../..');
const iconsDir = join(repoRoot, 'port/icons/win32');
const codeIssPath = join(repoRoot, 'port/tools/windows/code.iss');

// All 142 extensions registered by upstream microsoft/vscode@1.151.0 build/win32/code.iss.
const UPSTREAM_EXTENSIONS = [
	'ascx', 'asp', 'aspx', 'bash', 'bash_login', 'bash_logout', 'bash_profile', 'bashrc', 'bib', 'bowerrc',
	'c', 'c++', 'cc', 'cfg', 'cjs', 'clj', 'cljs', 'cljx', 'clojure', 'cls',
	'cmake', 'code-workspace', 'coffee', 'config', 'containerfile', 'cpp', 'cs', 'cshtml', 'csproj', 'css',
	'csv', 'csx', 'ctp', 'cxx', 'dart', 'diff', 'dockerfile', 'dot', 'dtd', 'editorconfig',
	'edn', 'erb', 'eyaml', 'eyml', 'fs', 'fsi', 'fsscript', 'fsx', 'gemspec', 'gitattributes',
	'gitconfig', 'gitignore', 'go', 'gradle', 'groovy', 'h', 'h++', 'handlebars', 'hbs', 'hh',
	'hpp', 'htm', 'html', 'hxx', 'ini', 'ipynb', 'jade', 'jav', 'java', 'js',
	'jscsrc', 'jshintrc', 'jshtm', 'json', 'jsp', 'jsx', 'less', 'log', 'lua', 'm',
	'makefile', 'markdown', 'md', 'mdoc', 'mdown', 'mdtext', 'mdtxt', 'mdwn', 'mjs', 'mk',
	'mkd', 'mkdn', 'ml', 'mli', 'npmignore', 'php', 'phtml', 'pl', 'pl6', 'plist',
	'pm', 'pm6', 'pod', 'pp', 'profile', 'properties', 'ps1', 'psd1', 'psgi', 'psm1',
	'py', 'pyi', 'r', 'rb', 'rhistory', 'rprofile', 'rs', 'rst', 'rt', 'sass',
	'scss', 'sh', 'shtml', 'sql', 'svg', 't', 'tex', 'toml', 'ts', 'tsx',
	'txt', 'vb', 'vue', 'wxi', 'wxl', 'wxs', 'xaml', 'xhtml', 'xml', 'yaml',
	'yml', 'zsh',
] as const;

const DOTFILE_EXTENSIONS = new Set([
	'bash_login', 'bash_logout', 'bash_profile', 'bashrc', 'bowerrc', 'editorconfig', 'env',
	'gitattributes', 'gitconfig', 'gitignore', 'jscsrc', 'jshintrc', 'npmignore', 'profile',
	'rhistory', 'rprofile',
]);

test('FILE_ICONS matches port/icons/win32/*.ico 1:1 with valid 9-resolution binaries', () => {
	const declaredNames = FILE_ICONS.map(icon => icon.name);
	expect(new Set(declaredNames).size).toBe(declaredNames.length);
	expect(declaredNames).toContain('default');
	expect(declaredNames).toContain('workspace');
	for (const icon of FILE_ICONS) {
		expect(icon.accent).toMatch(/^#[0-9A-F]{6}$/i);
		if (icon.secondaryAccent) {
			expect(icon.secondaryAccent).toMatch(/^#[0-9A-F]{6}$/i);
		}
	}

	const actualFiles = readdirSync(iconsDir).sort();
	const expectedFiles = declaredNames.map(name => `${name}.ico`).sort();
	expect(actualFiles).toEqual(expectedFiles);

	for (const icon of FILE_ICONS) {
		const bytes = readFileSync(join(iconsDir, `${icon.name}.ico`));
		expect(bytes.byteLength).toBeLessThanOrEqual(MAX_ICO_BYTES);

		const entries = parseIcoDirectory(bytes);
		expect(entries.map(e => e.width)).toEqual([...WIN32_ICON_SIZES]);
		expect(entries.map(e => e.height)).toEqual([...WIN32_ICON_SIZES]);

		for (const entry of entries) {
			expect(entry.bitCount).toBe(32);
			if (BMP_ICON_SIZES.has(entry.width)) {
				expect(entry.format).toBe('bmp');
			} else {
				expect(PNG_ICON_SIZES.has(entry.width)).toBe(true);
				expect(entry.format).toBe('png');
			}
		}
	}
});

test('FILE_ASSOCIATIONS is sorted, unique, covers all upstream extensions, and exercises every icon', () => {
	const iconNames = new Set(FILE_ICONS.map(icon => icon.name));
	const seenExts = new Set<string>();
	const usedIcons = new Set<string>();

	for (let i = 0; i < FILE_ASSOCIATIONS.length; i++) {
		const entry = FILE_ASSOCIATIONS[i];
		expect(entry.ext).toMatch(/^[a-z0-9][a-z0-9+_-]*$/);
		expect(entry.label.length).toBeGreaterThan(0);
		expect(entry.label).not.toContain(',');
		expect(seenExts.has(entry.ext)).toBe(false);
		seenExts.add(entry.ext);

		if (i > 0) {
			expect(FILE_ASSOCIATIONS[i - 1].ext < entry.ext).toBe(true);
		}
		expect(iconNames.has(entry.icon)).toBe(true);
		usedIcons.add(entry.icon);

		expect(Boolean(entry.alwaysShowExt)).toBe(DOTFILE_EXTENSIONS.has(entry.ext));
	}

	for (const ext of UPSTREAM_EXTENSIONS) {
		expect(seenExts.has(ext)).toBe(true);
	}
	for (const icon of iconNames) {
		expect(usedIcons.has(icon)).toBe(true);
	}
});

test('code.iss keeps User/System HKA isolation and matches FILE_ASSOCIATIONS 1:1', () => {
	const iss = readFileSync(codeIssPath, 'utf8');
	const lines = iss.split(/\r?\n/);

	expect(iss).toContain('ChangesAssociations=true');
	expect(lines.some(line => /^Name:\s*"associatewithfiles";/.test(line) && !/unchecked/i.test(line))).toBe(true);

	const emitted: { ext: string; label: string; icon: string; alwaysShowExt: boolean }[] = [];
	for (const line of lines) {
		const match = line.match(/^#emit FileAssociation\("([^"]+)",\s*"([^"]+)",\s*"([^"]+)"(?:,\s*(1))?\)$/);
		if (match) {
			emitted.push({
				ext: match[1],
				label: match[2],
				icon: match[3],
				alwaysShowExt: match[4] === '1',
			});
		} else if (line.startsWith('#emit FileAssociation')) {
			throw new Error(`Malformed #emit line in code.iss: ${line}`);
		}
	}

	expect(emitted).toEqual(
		FILE_ASSOCIATIONS.map(entry => ({
			ext: entry.ext,
			label: entry.label,
			icon: entry.icon,
			alwaysShowExt: Boolean(entry.alwaysShowExt),
		})),
	);

	// Ensure no hardcoded HKCU/HKLM leaked into the Registry section or ISPP FileAssociation macro.
	const registryStart = lines.findIndex(line => line.trim() === '[Registry]');
	const codeStart = lines.findIndex(line => line.trim() === '[Code]');
	expect(registryStart).toBeGreaterThan(0);
	expect(codeStart).toBeGreaterThan(registryStart);

	const macroAndRegistry = lines.slice(lines.findIndex(line => line.startsWith('#define FileAssociation')), codeStart).join('\n');
	expect(macroAndRegistry).not.toMatch(/Root:\s*HK(CU|LM)/i);

	// Every newly created association / capability / fallback key must participate in clean uninstall.
	const rootKeyMarker = 'Subkey: "Software\\{#RegValueName}"; ValueType: none; Flags: uninsdeletekeyifempty';
	const ownershipKeyMarker = 'Subkey: "{#OwnershipKey}"';
	expect(iss).toContain(rootKeyMarker);
	expect(iss).toContain(ownershipKeyMarker);
	expect(iss.indexOf(rootKeyMarker)).toBeLessThan(iss.indexOf(ownershipKeyMarker));
	expect(iss).toContain('Subkey: "Software\\{#RegValueName}\\Capabilities"; ValueType: string; ValueName: "ApplicationName"');
	expect(iss).toContain('Subkey: "Software\\RegisteredApplications"; ValueType: string; ValueName: "{#RegValueName}"; ValueData: "Software\\{#RegValueName}\\Capabilities"; Flags: uninsdeletevalue; Tasks: associatewithfiles');
	expect(iss).toContain("IconName + '.ico,0\"");
});

test('parseIcoDirectory rejects truncated PNG frames', () => {
	const original = readFileSync(join(iconsDir, 'rust.ico'));
	const entries = parseIcoDirectory(original);
	const lastIndex = entries.length - 1;
	const pngEntry = entries[lastIndex];
	expect(pngEntry.format).toBe('png');
	expect(pngEntry.imageOffset + pngEntry.bytesInRes).toBe(original.byteLength);

	const makeTruncatedIco = (newPngBytes: number) => {
		const copy = new Uint8Array(pngEntry.imageOffset + newPngBytes);
		copy.set(original.subarray(0, copy.length));
		new DataView(copy.buffer).setUint32(6 + lastIndex * 16 + 8, newPngBytes, true);
		return copy;
	};

	expect(() => parseIcoDirectory(makeTruncatedIco(32))).toThrow(/truncated/i);
	expect(() => parseIcoDirectory(makeTruncatedIco(pngEntry.bytesInRes - 12))).toThrow(/IEND|incomplete/i);
});

test('the package carries the command line scripts, the icons and the list rscode-register reads', () => {
	const out = mkdtempSync(join(tmpdir(), 'rscode-launchers-'));
	try {
		writeLaunchers(out, { applicationName: 'rscode', quality: 'stable' });
		writeFileIcons(join(out, 'resources/app'));
		const read = (file: string) => readFileSync(join(out, file), 'utf8');
		expect(readdirSync(join(out, 'bin')).sort()).toEqual(['rscode', 'rscode-register.cmd', 'rscode-register.ps1', 'rscode.cmd']);
		expect(read('bin/rscode.cmd')).toContain('"%~dp0..\\rscode.exe" "%~dp0..\\resources\\app\\out\\cli.js" %*\r\n');
		const shell = read('bin/rscode');
		expect(shell).toStartWith('#!/usr/bin/env sh\n');
		expect(shell).not.toContain('\r');
		expect(shell).toContain('\nNAME="rscode"\n');
		expect(shell + read('bin/rscode.cmd')).not.toContain('@@');
		// cmd.exe misreads labels in a file with bare line feeds, Windows PowerShell non-ASCII without a BOM.
		expect(read('bin/rscode-register.cmd').replaceAll('\r\n', '')).not.toContain('\n');
		expect(read('bin/rscode-register.ps1')).toMatch(/^[\x00-\x7f]*$/);
		const icons = 'resources/app/resources/win32';
		const types = JSON.parse(read(`${icons}/file-associations.json`));
		expect(types).toEqual(FILE_ASSOCIATIONS);
		for (const { icon } of types) {
			expect(existsSync(join(out, icons, `${icon}.ico`))).toBe(true);
		}
	} finally {
		rmSync(out, { recursive: true, force: true });
	}
});

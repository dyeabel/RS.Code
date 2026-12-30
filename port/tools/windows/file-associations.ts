// Canonical specification for RSCode's Windows file-association icons and Inno Setup registry bindings.
// Both the offline icon generator (generate-file-icons.ts) and the CI contract suite (file-associations.test.ts)
// consume this module so port/icons/win32/*.ico, port/tools/windows/code.iss, and package-windows never drift.

export const WIN32_ICON_SIZES = [16, 20, 24, 32, 48, 64, 96, 128, 256] as const;
export const BMP_ICON_SIZES = new Set<number>([16, 20, 24, 32, 48, 64, 96, 128]);
export const PNG_ICON_SIZES = new Set<number>([256]);
export const MAX_ICO_BYTES = 160 * 1024;

export type FileIconKind =
	| 'badge'
	| 'chevron'
	| 'containers'
	| 'cpp'
	| 'csharp'
	| 'css'
	| 'dart'
	| 'database'
	| 'default'
	| 'diamond'
	| 'gear'
	| 'go'
	| 'html'
	| 'markdown'
	| 'orbit'
	| 'planet'
	| 'powershell'
	| 'python'
	| 'shell'
	| 'workspace'
	| 'zig';

export const FILE_ICONS = [
	{ name: 'default', kind: 'default', accent: '#8C95A3', smallGlyph: '', largeGlyph: '' },
	{ name: 'workspace', kind: 'workspace', accent: '#FF5C1F', smallGlyph: '', largeGlyph: '' },
	{ name: 'bower', kind: 'badge', accent: '#C65832', smallGlyph: 'BW', largeGlyph: 'BW' },
	{ name: 'c', kind: 'badge', accent: '#4774A6', smallGlyph: 'C', largeGlyph: 'C' },
	{ name: 'config', kind: 'gear', accent: '#566573', smallGlyph: '', largeGlyph: '' },
	{ name: 'cpp', kind: 'cpp', accent: '#3770A3', smallGlyph: 'C+', largeGlyph: 'C++' },
	{ name: 'csharp', kind: 'csharp', accent: '#6B4696', smallGlyph: 'C#', largeGlyph: 'C#' },
	{ name: 'css', kind: 'css', accent: '#3474B3', smallGlyph: '#', largeGlyph: '#' },
	{ name: 'dart', kind: 'dart', accent: '#1B77B5', smallGlyph: '', largeGlyph: '' },
	{ name: 'docker', kind: 'containers', accent: '#246BB5', smallGlyph: '', largeGlyph: '' },
	{ name: 'go', kind: 'go', accent: '#2B8CA8', smallGlyph: 'GO', largeGlyph: 'GO' },
	{ name: 'html', kind: 'html', accent: '#C85A2B', smallGlyph: '<>', largeGlyph: '</>' },
	{ name: 'jade', kind: 'badge', accent: '#785237', smallGlyph: 'PG', largeGlyph: 'PUG' },
	{ name: 'java', kind: 'badge', accent: '#B83E2B', smallGlyph: 'JV', largeGlyph: 'JAVA' },
	{ name: 'javascript', kind: 'badge', accent: '#BFA122', smallGlyph: 'JS', largeGlyph: 'JS' },
	{ name: 'json', kind: 'badge', accent: '#B59A20', smallGlyph: '{}', largeGlyph: '{}' },
	{ name: 'kotlin', kind: 'badge', accent: '#6C52BD', smallGlyph: 'KT', largeGlyph: 'KT' },
	{ name: 'less', kind: 'badge', accent: '#2D4C7A', smallGlyph: '{L}', largeGlyph: '{L}' },
	{ name: 'lua', kind: 'planet', accent: '#27468F', smallGlyph: '', largeGlyph: '' },
	{ name: 'markdown', kind: 'markdown', accent: '#2F3A47', smallGlyph: 'M↓', largeGlyph: 'M↓' },
	{ name: 'nix', kind: 'badge', accent: '#476FB5', smallGlyph: 'NX', largeGlyph: 'NIX' },
	{ name: 'php', kind: 'badge', accent: '#63528F', smallGlyph: 'PH', largeGlyph: 'PHP' },
	{ name: 'powershell', kind: 'powershell', accent: '#1C4E8A', smallGlyph: 'PS', largeGlyph: 'PS>' },
	{ name: 'python', kind: 'python', accent: '#3973A3', secondaryAccent: '#CFA026', smallGlyph: 'PY', largeGlyph: 'PY' },
	{ name: 'react', kind: 'orbit', accent: '#268FA8', smallGlyph: '', largeGlyph: '' },
	{ name: 'ruby', kind: 'diamond', accent: '#BA3434', smallGlyph: '', largeGlyph: '' },
	{ name: 'rust', kind: 'badge', accent: '#B54424', smallGlyph: 'RS', largeGlyph: 'RS' },
	{ name: 'sass', kind: 'badge', accent: '#B64A7C', smallGlyph: 'SC', largeGlyph: 'SCSS' },
	{ name: 'shell', kind: 'shell', accent: '#36474F', smallGlyph: '>_', largeGlyph: '>_' },
	{ name: 'sql', kind: 'database', accent: '#26748A', smallGlyph: '', largeGlyph: '' },
	{ name: 'svelte', kind: 'badge', accent: '#C94524', smallGlyph: 'SV', largeGlyph: 'SV' },
	{ name: 'swift', kind: 'badge', accent: '#CE512E', smallGlyph: 'SW', largeGlyph: 'SWIFT' },
	{ name: 'toml', kind: 'badge', accent: '#7D5736', smallGlyph: 'TM', largeGlyph: '[T]' },
	{ name: 'typescript', kind: 'badge', accent: '#2E74B5', smallGlyph: 'TS', largeGlyph: 'TS' },
	{ name: 'vue', kind: 'chevron', accent: '#3C996E', smallGlyph: '', largeGlyph: '' },
	{ name: 'xml', kind: 'badge', accent: '#BE6527', smallGlyph: 'XM', largeGlyph: 'XML' },
	{ name: 'yaml', kind: 'badge', accent: '#9B364B', smallGlyph: 'YM', largeGlyph: 'YML' },
	{ name: 'zig', kind: 'zig', accent: '#C0841A', smallGlyph: '', largeGlyph: '' },
] as const satisfies readonly {
	name: string;
	kind: FileIconKind;
	accent: string;
	secondaryAccent?: string;
	smallGlyph: string;
	largeGlyph: string;
}[];

export type FileIconName = (typeof FILE_ICONS)[number]['name'];
export type FileIconSpec = (typeof FILE_ICONS)[number];

export interface FileAssociationEntry {
	readonly ext: string;
	readonly label: string;
	readonly icon: FileIconName;
	readonly alwaysShowExt?: boolean;
}

// Sorted strictly by ASCII code point (`ext`). All 142 upstream VS Code 1.151.0 extensions plus modern core types.
export const FILE_ASSOCIATIONS: readonly FileAssociationEntry[] = [
	{ ext: 'ascx', label: 'ASCX', icon: 'xml' },
	{ ext: 'asp', label: 'ASP', icon: 'html' },
	{ ext: 'aspx', label: 'ASPX', icon: 'html' },
	{ ext: 'bash', label: 'Bash', icon: 'shell' },
	{ ext: 'bash_login', label: 'Bash Login', icon: 'shell', alwaysShowExt: true },
	{ ext: 'bash_logout', label: 'Bash Logout', icon: 'shell', alwaysShowExt: true },
	{ ext: 'bash_profile', label: 'Bash Profile', icon: 'shell', alwaysShowExt: true },
	{ ext: 'bashrc', label: 'Bash RC', icon: 'shell', alwaysShowExt: true },
	{ ext: 'bib', label: 'BibTeX', icon: 'default' },
	{ ext: 'bowerrc', label: 'Bower RC', icon: 'bower', alwaysShowExt: true },
	{ ext: 'c', label: 'C', icon: 'c' },
	{ ext: 'c++', label: 'C++', icon: 'cpp' },
	{ ext: 'cc', label: 'C++', icon: 'cpp' },
	{ ext: 'cfg', label: 'Configuration', icon: 'config' },
	{ ext: 'cjs', label: 'JavaScript', icon: 'javascript' },
	{ ext: 'clj', label: 'Clojure', icon: 'default' },
	{ ext: 'cljs', label: 'ClojureScript', icon: 'default' },
	{ ext: 'cljx', label: 'CLJX', icon: 'default' },
	{ ext: 'clojure', label: 'Clojure', icon: 'default' },
	{ ext: 'cls', label: 'LaTeX', icon: 'default' },
	{ ext: 'cmake', label: 'CMake', icon: 'default' },
	{ ext: 'code-workspace', label: 'Code Workspace', icon: 'workspace' },
	{ ext: 'coffee', label: 'CoffeeScript', icon: 'default' },
	{ ext: 'config', label: 'Configuration', icon: 'config' },
	{ ext: 'containerfile', label: 'Containerfile', icon: 'docker' },
	{ ext: 'cpp', label: 'C++', icon: 'cpp' },
	{ ext: 'cs', label: 'C#', icon: 'csharp' },
	{ ext: 'cshtml', label: 'CSHTML', icon: 'html' },
	{ ext: 'csproj', label: 'C# Project', icon: 'xml' },
	{ ext: 'css', label: 'CSS', icon: 'css' },
	{ ext: 'csv', label: 'Comma Separated Values', icon: 'default' },
	{ ext: 'csx', label: 'C# Script', icon: 'csharp' },
	{ ext: 'ctp', label: 'CakePHP Template', icon: 'default' },
	{ ext: 'cts', label: 'TypeScript', icon: 'typescript' },
	{ ext: 'cxx', label: 'C++', icon: 'cpp' },
	{ ext: 'dart', label: 'Dart', icon: 'dart' },
	{ ext: 'diff', label: 'Diff', icon: 'default' },
	{ ext: 'dockerfile', label: 'Dockerfile', icon: 'docker' },
	{ ext: 'dot', label: 'Dot', icon: 'default' },
	{ ext: 'dtd', label: 'Document Type Definition', icon: 'xml' },
	{ ext: 'editorconfig', label: 'Editor Config', icon: 'config', alwaysShowExt: true },
	{ ext: 'edn', label: 'Extensible Data Notation', icon: 'default' },
	{ ext: 'env', label: 'Environment', icon: 'config', alwaysShowExt: true },
	{ ext: 'erb', label: 'Ruby', icon: 'ruby' },
	{ ext: 'eyaml', label: 'Hiera Eyaml', icon: 'yaml' },
	{ ext: 'eyml', label: 'Hiera Eyaml', icon: 'yaml' },
	{ ext: 'fs', label: 'F#', icon: 'default' },
	{ ext: 'fsi', label: 'F# Signature', icon: 'default' },
	{ ext: 'fsscript', label: 'F# Script', icon: 'default' },
	{ ext: 'fsx', label: 'F# Script', icon: 'default' },
	{ ext: 'gemspec', label: 'Gemspec', icon: 'ruby' },
	{ ext: 'gitattributes', label: 'Git Attributes', icon: 'config', alwaysShowExt: true },
	{ ext: 'gitconfig', label: 'Git Config', icon: 'config', alwaysShowExt: true },
	{ ext: 'gitignore', label: 'Git Ignore', icon: 'config', alwaysShowExt: true },
	{ ext: 'go', label: 'Go', icon: 'go' },
	{ ext: 'gradle', label: 'Gradle', icon: 'default' },
	{ ext: 'groovy', label: 'Groovy', icon: 'default' },
	{ ext: 'h', label: 'C Header', icon: 'c' },
	{ ext: 'h++', label: 'C++ Header', icon: 'cpp' },
	{ ext: 'handlebars', label: 'Handlebars', icon: 'default' },
	{ ext: 'hbs', label: 'Handlebars', icon: 'default' },
	{ ext: 'hh', label: 'C++ Header', icon: 'cpp' },
	{ ext: 'hpp', label: 'C++ Header', icon: 'cpp' },
	{ ext: 'htm', label: 'HTML', icon: 'html' },
	{ ext: 'html', label: 'HTML', icon: 'html' },
	{ ext: 'hxx', label: 'C++ Header', icon: 'cpp' },
	{ ext: 'ini', label: 'INI', icon: 'config' },
	{ ext: 'ipynb', label: 'Jupyter', icon: 'python' },
	{ ext: 'jade', label: 'Jade', icon: 'jade' },
	{ ext: 'jav', label: 'Java', icon: 'java' },
	{ ext: 'java', label: 'Java', icon: 'java' },
	{ ext: 'js', label: 'JavaScript', icon: 'javascript' },
	{ ext: 'jscsrc', label: 'JSCS RC', icon: 'javascript', alwaysShowExt: true },
	{ ext: 'jshintrc', label: 'JSHint RC', icon: 'javascript', alwaysShowExt: true },
	{ ext: 'jshtm', label: 'JavaScript HTML Template', icon: 'html' },
	{ ext: 'json', label: 'JSON', icon: 'json' },
	{ ext: 'json5', label: 'JSON5', icon: 'json' },
	{ ext: 'jsonc', label: 'JSON with Comments', icon: 'json' },
	{ ext: 'jsp', label: 'Java Server Pages', icon: 'html' },
	{ ext: 'jsx', label: 'JavaScript', icon: 'react' },
	{ ext: 'kt', label: 'Kotlin', icon: 'kotlin' },
	{ ext: 'kts', label: 'Kotlin Script', icon: 'kotlin' },
	{ ext: 'less', label: 'LESS', icon: 'less' },
	{ ext: 'log', label: 'Log file', icon: 'default' },
	{ ext: 'lua', label: 'Lua', icon: 'lua' },
	{ ext: 'm', label: 'Objective C', icon: 'default' },
	{ ext: 'makefile', label: 'Makefile', icon: 'default' },
	{ ext: 'markdown', label: 'Markdown', icon: 'markdown' },
	{ ext: 'md', label: 'Markdown', icon: 'markdown' },
	{ ext: 'mdoc', label: 'MDoc', icon: 'markdown' },
	{ ext: 'mdown', label: 'Markdown', icon: 'markdown' },
	{ ext: 'mdtext', label: 'Markdown', icon: 'markdown' },
	{ ext: 'mdtxt', label: 'Markdown', icon: 'markdown' },
	{ ext: 'mdwn', label: 'Markdown', icon: 'markdown' },
	{ ext: 'mdx', label: 'MDX', icon: 'markdown' },
	{ ext: 'mjs', label: 'JavaScript', icon: 'javascript' },
	{ ext: 'mk', label: 'Makefile', icon: 'default' },
	{ ext: 'mkd', label: 'Markdown', icon: 'markdown' },
	{ ext: 'mkdn', label: 'Markdown', icon: 'markdown' },
	{ ext: 'ml', label: 'OCaml', icon: 'default' },
	{ ext: 'mli', label: 'OCaml', icon: 'default' },
	{ ext: 'mts', label: 'TypeScript', icon: 'typescript' },
	{ ext: 'nix', label: 'Nix', icon: 'nix' },
	{ ext: 'npmignore', label: 'NPM Ignore', icon: 'config', alwaysShowExt: true },
	{ ext: 'php', label: 'PHP', icon: 'php' },
	{ ext: 'phtml', label: 'PHP HTML', icon: 'html' },
	{ ext: 'pl', label: 'Perl', icon: 'default' },
	{ ext: 'pl6', label: 'Perl 6', icon: 'default' },
	{ ext: 'plist', label: 'Properties file', icon: 'config' },
	{ ext: 'pm', label: 'Perl Module', icon: 'default' },
	{ ext: 'pm6', label: 'Perl 6 Module', icon: 'default' },
	{ ext: 'pod', label: 'Perl POD', icon: 'default' },
	{ ext: 'pp', label: 'Perl', icon: 'default' },
	{ ext: 'profile', label: 'Profile', icon: 'shell', alwaysShowExt: true },
	{ ext: 'properties', label: 'Properties', icon: 'config' },
	{ ext: 'ps1', label: 'PowerShell', icon: 'powershell' },
	{ ext: 'psd1', label: 'PowerShell Module Manifest', icon: 'powershell' },
	{ ext: 'psgi', label: 'Perl CGI', icon: 'default' },
	{ ext: 'psm1', label: 'PowerShell Module', icon: 'powershell' },
	{ ext: 'pug', label: 'Pug', icon: 'jade' },
	{ ext: 'py', label: 'Python', icon: 'python' },
	{ ext: 'pyi', label: 'Python', icon: 'python' },
	{ ext: 'r', label: 'R', icon: 'default' },
	{ ext: 'rb', label: 'Ruby', icon: 'ruby' },
	{ ext: 'rhistory', label: 'R History', icon: 'shell', alwaysShowExt: true },
	{ ext: 'rprofile', label: 'R Profile', icon: 'shell', alwaysShowExt: true },
	{ ext: 'rs', label: 'Rust', icon: 'rust' },
	{ ext: 'rst', label: 'Restructured Text', icon: 'default' },
	{ ext: 'rt', label: 'Rich Text', icon: 'default' },
	{ ext: 'sass', label: 'Sass', icon: 'sass' },
	{ ext: 'scss', label: 'Sass', icon: 'sass' },
	{ ext: 'sh', label: 'SH', icon: 'shell' },
	{ ext: 'shtml', label: 'SHTML', icon: 'html' },
	{ ext: 'sql', label: 'SQL', icon: 'sql' },
	{ ext: 'svelte', label: 'Svelte', icon: 'svelte' },
	{ ext: 'svg', label: 'SVG', icon: 'default' },
	{ ext: 'swift', label: 'Swift', icon: 'swift' },
	{ ext: 't', label: 'Perl', icon: 'default' },
	{ ext: 'tex', label: 'LaTeX', icon: 'default' },
	{ ext: 'toml', label: 'Toml', icon: 'toml' },
	{ ext: 'ts', label: 'TypeScript', icon: 'typescript' },
	{ ext: 'tsx', label: 'TypeScript', icon: 'react' },
	{ ext: 'txt', label: 'Text', icon: 'default' },
	{ ext: 'vb', label: 'Visual Basic', icon: 'default' },
	{ ext: 'vue', label: 'VUE', icon: 'vue' },
	{ ext: 'wxi', label: 'WiX Include', icon: 'default' },
	{ ext: 'wxl', label: 'WiX Localization', icon: 'default' },
	{ ext: 'wxs', label: 'WiX', icon: 'default' },
	{ ext: 'xaml', label: 'XAML', icon: 'xml' },
	{ ext: 'xhtml', label: 'HTML', icon: 'html' },
	{ ext: 'xml', label: 'XML', icon: 'xml' },
	{ ext: 'yaml', label: 'Yaml', icon: 'yaml' },
	{ ext: 'yml', label: 'Yaml', icon: 'yaml' },
	{ ext: 'zig', label: 'Zig', icon: 'zig' },
	{ ext: 'zsh', label: 'ZSH', icon: 'shell' },
];

export interface IcoEntryInfo {
	readonly width: number;
	readonly height: number;
	readonly bitCount: number;
	readonly format: 'png' | 'bmp';
	readonly bytesInRes: number;
	readonly imageOffset: number;
	readonly payload: Uint8Array;
}

const PNG_MAGIC = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a] as const;

export function parseIcoDirectory(bytes: Uint8Array): IcoEntryInfo[] {
	if (bytes.byteLength < 6) {
		throw new Error('ICO header truncated');
	}
	const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
	const reserved = view.getUint16(0, true);
	const type = view.getUint16(2, true);
	const count = view.getUint16(4, true);
	if (reserved !== 0 || type !== 1 || count === 0) {
		throw new Error(`Invalid ICO header: reserved=${reserved}, type=${type}, count=${count}`);
	}
	const directoryEnd = 6 + count * 16;
	if (bytes.byteLength < directoryEnd) {
		throw new Error(`ICO directory truncated: need ${directoryEnd}, got ${bytes.byteLength}`);
	}

	const entries: IcoEntryInfo[] = [];
	for (let i = 0; i < count; i++) {
		const offset = 6 + i * 16;
		const width = bytes[offset] === 0 ? 256 : bytes[offset];
		const height = bytes[offset + 1] === 0 ? 256 : bytes[offset + 1];
		const bitCount = view.getUint16(offset + 6, true);
		const bytesInRes = view.getUint32(offset + 8, true);
		const imageOffset = view.getUint32(offset + 12, true);
		if (imageOffset < directoryEnd || imageOffset + bytesInRes > bytes.byteLength) {
			throw new Error(`ICO entry ${i} (${width}x${height}) out of bounds`);
		}
		const payload = bytes.subarray(imageOffset, imageOffset + bytesInRes);
		const format = parseFramePayload(payload, width, height, i);
		entries.push({ width, height, bitCount, format, bytesInRes, imageOffset, payload });
	}
	return entries;
}

function parseFramePayload(payload: Uint8Array, width: number, height: number, index: number): 'png' | 'bmp' {
	const view = new DataView(payload.buffer, payload.byteOffset, payload.byteLength);
	const isPng = payload.length >= 8 && PNG_MAGIC.every((byte, idx) => payload[idx] === byte);
	if (isPng) {
		let offset = 8;
		let sawIhdr = false;
		let sawIdat = false;
		let sawIend = false;
		while (offset < payload.length) {
			if (offset + 12 > payload.length) {
				throw new Error(`ICO PNG entry ${index} truncated chunk header at ${offset}`);
			}
			const chunkLen = view.getUint32(offset, false);
			if (chunkLen > payload.length - offset - 12) {
				throw new Error(`ICO PNG entry ${index} truncated chunk payload at ${offset} (len=${chunkLen})`);
			}
			const chunkType = String.fromCharCode(payload[offset + 4], payload[offset + 5], payload[offset + 6], payload[offset + 7]);
			const chunkEnd = offset + 12 + chunkLen;
			if (offset === 8) {
				if (chunkType !== 'IHDR' || chunkLen !== 13) {
					throw new Error(`ICO PNG entry ${index} expected 13-byte IHDR first, got ${chunkType} (${chunkLen})`);
				}
				const pngWidth = view.getUint32(offset + 8, false);
				const pngHeight = view.getUint32(offset + 12, false);
				if (pngWidth !== width || pngHeight !== height) {
					throw new Error(`ICO PNG entry ${index} IHDR mismatch: expected ${width}x${height}, got ${pngWidth}x${pngHeight}`);
				}
				sawIhdr = true;
			} else if (chunkType === 'IDAT') {
				sawIdat = true;
			} else if (chunkType === 'IEND') {
				if (chunkLen !== 0 || chunkEnd !== payload.length) {
					throw new Error(`ICO PNG entry ${index} invalid trailing IEND chunk`);
				}
				sawIend = true;
			}
			offset = chunkEnd;
		}
		if (!sawIhdr || !sawIdat || !sawIend) {
			throw new Error(`ICO PNG entry ${index} incomplete chunks (IHDR=${sawIhdr}, IDAT=${sawIdat}, IEND=${sawIend})`);
		}
		return 'png';
	}

	if (payload.length < 40) {
		throw new Error(`ICO BMP entry ${index} (${width}x${height}) smaller than BITMAPINFOHEADER`);
	}
	const headerSize = view.getUint32(0, true);
	const biWidth = view.getInt32(4, true);
	const biHeight = view.getInt32(8, true);
	const biPlanes = view.getUint16(12, true);
	const biBitCount = view.getUint16(14, true);
	const biCompression = view.getUint32(16, true);
	const expectedMaskBytes = Math.ceil(width / 32) * 4 * height;
	const expectedBytes = 40 + width * height * 4 + expectedMaskBytes;
	if (
		headerSize !== 40
		|| biWidth !== width
		|| biHeight !== height * 2
		|| biPlanes !== 1
		|| biBitCount !== 32
		|| biCompression !== 0
		|| payload.length !== expectedBytes
	) {
		throw new Error(
			`ICO BMP entry ${index} (${width}x${height}) invalid DIB: header=${headerSize}, dims=${biWidth}x${biHeight}, planes=${biPlanes}, bpp=${biBitCount}, comp=${biCompression}, len=${payload.length}/${expectedBytes}`,
		);
	}

	let hasOpaquePixel = false;
	for (let p = 40 + 3; p < 40 + width * height * 4; p += 4) {
		if (payload[p] > 0) {
			hasOpaquePixel = true;
			break;
		}
	}
	if (!hasOpaquePixel) {
		throw new Error(`ICO BMP entry ${index} (${width}x${height}) has empty alpha channel`);
	}
	return 'bmp';
}

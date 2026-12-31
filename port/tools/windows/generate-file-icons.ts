#!/usr/bin/env bun
// Offline generator for RSCode's multi-resolution Windows document icons (port/icons/win32/*.ico).
// Renders classical, architectural document icons using pre-extracted Inter Bold Bezier outlines (glyph-paths.ts)
// and precision geometry across dual optical masters: small (16–32 px) and large (48–256 px), encoded as 32-bit BGRA
// BMP DIBs (16–128 px) and a max-compressed 32-bit RGBA PNG frame (256 px) to match Windows GDI+ and upstream VS Code.
//
// Usage:
//   RESVG_MODULE=<path-to-@resvg/resvg-js> bun port/tools/windows/generate-file-icons.ts [--preview <dir>]

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { deflateSync } from 'node:zlib';
import {
	BMP_ICON_SIZES,
	FILE_ICONS,
	type FileIconSpec,
	parseIcoDirectory,
	WIN32_ICON_SIZES,
} from './file-associations.ts';
import { INTER_GLYPHS, renderTextPath } from './glyph-paths.ts';

const SMALL_OPTICAL_SIZES = new Set<number>([16, 20, 24, 32]);

interface ResvgPixelBuffer {
	width: number;
	height: number;
	pixels: Uint8Array;
}

interface ResvgConstructor {
	new (svg: string, options?: { fitTo?: { mode: 'width'; value: number } }): { render(): ResvgPixelBuffer };
}

// RSCode cursor mark derived directly from port/AppIcon.icon/Assets/body.svg and eyes.svg.
function renderTuckedCornerMark(x: number, y: number, size: number, rx: number, detailed: boolean): string {
	const scale = (size / 1024).toFixed(6);
	const inner = detailed
		? `<rect x="322" y="172" width="380" height="680" rx="120" fill="#111111" transform="skewX(-10) translate(90 0)"/><g fill="#ffffff" transform="skewX(-10) translate(90 0)"><rect x="436" y="350" width="68" height="88" rx="14"/><rect x="560" y="350" width="68" height="88" rx="14"/></g>`
		: `<rect x="290" y="150" width="440" height="720" rx="120" fill="#111111" transform="skewX(-10) translate(90 0)"/>`;
	return [
		`<rect x="${x}" y="${y}" width="${size}" height="${size}" rx="${rx}" fill="#FF5C1F" stroke="#000000" stroke-opacity="0.10" stroke-width="${detailed ? '1' : '0.4'}"/>`,
		`<g transform="translate(${x} ${y}) scale(${scale})">${inner}</g>`,
	].join('');
}

// Precision polar-computed 8-tooth involute gear polygon centered at (0, 0).
function buildGearPath(outerR: number, rootR: number, innerR: number): string {
	const teeth = 8;
	const points: string[] = [];
	const halfOuter = 0.145;
	const halfRoot = 0.215;

	for (let i = 0; i < teeth; i++) {
		const center = (i * 2 * Math.PI) / teeth;
		const coords: [number, number][] = [
			[rootR * Math.cos(center - halfRoot), rootR * Math.sin(center - halfRoot)],
			[outerR * Math.cos(center - halfOuter), outerR * Math.sin(center - halfOuter)],
			[outerR * Math.cos(center + halfOuter), outerR * Math.sin(center + halfOuter)],
			[rootR * Math.cos(center + halfRoot), rootR * Math.sin(center + halfRoot)],
		];
		for (const [px, py] of coords) {
			points.push(`${points.length === 0 ? 'M' : 'L'}${px.toFixed(2)} ${py.toFixed(2)}`);
		}
	}
	const hole = `M${innerR} 0 A${innerR} ${innerR} 0 1 0 ${-innerR} 0 A${innerR} ${innerR} 0 1 0 ${innerR} 0 Z`;
	return `${points.join(' ')} Z ${hole}`;
}

// Sharp-edged architectural `#` polygon centered at (cx, cy).
function renderArchitecturalHash(cx: number, cy: number, size: number, color: string): string {
	const s = size / 100;
	const t = 14;
	const skew = 10;
	return `<g transform="translate(${cx} ${cy}) scale(${s.toFixed(4)})" fill="${color}">
		<polygon points="${-24 + skew},-50 ${-24 + skew + t},-50 ${-24 - skew + t},50 ${-24 - skew},50"/>
		<polygon points="${10 + skew},-50 ${10 + skew + t},-50 ${10 - skew + t},50 ${10 - skew},50"/>
		<rect x="-48" y="-23" width="96" height="${t}"/>
		<rect x="-52" y="9" width="96" height="${t}"/>
	</g>`;
}

// Sharp architectural `</>` polygons centered at (cx, cy).
function renderArchitecturalCodeTags(cx: number, cy: number, width: number, showSlash: boolean, color: string): string {
	const s = width / 128;
	const slash = showSlash
		? '<polygon points="6,-36 20,-36 -6,36 -20,36"/>'
		: '';
	const shift = showSlash ? 0 : 12;
	return `<g transform="translate(${cx} ${cy}) scale(${s.toFixed(4)})" fill="${color}">
		<polygon points="${-58 + shift},0 ${-24 + shift},-32 ${-14 + shift},-22 ${-38 + shift},0 ${-14 + shift},22 ${-24 + shift},32"/>
		<polygon points="${58 - shift},0 ${24 - shift},-32 ${14 - shift},-22 ${38 - shift},0 ${14 - shift},22 ${24 - shift},32"/>
		${slash}
	</g>`;
}

// Two-tone unboxed `PY` with exact Inter Bold kerning around (cx, cy).
function renderTwoTonePython(cx: number, cy: number, capHeight: number, blue: string, gold: string): string {
	const p = INTER_GLYPHS.P;
	const y = INTER_GLYPHS.Y;
	const track = -5;
	const yX = p.adv + track;
	const minX = p.x1;
	const maxX = yX + y.x2;
	const minY = Math.min(p.y1, y.y1);
	const maxY = Math.max(p.y2, y.y2);
	const inkCx = (minX + maxX) / 2;
	const inkCy = (minY + maxY) / 2;
	const s = capHeight / 100;
	return `<g transform="translate(${cx} ${cy}) scale(${s.toFixed(5)}) translate(${(-inkCx).toFixed(2)} ${(-inkCy).toFixed(2)})">
		<path d="${p.d}" fill="${blue}"/>
		<path d="${y.d}" transform="translate(${yX.toFixed(1)} 0)" fill="${gold}"/>
	</g>`;
}

// Large optical `C++` (authoritative C + optically raised compact ++).
function renderCppMark(cx: number, cy: number, color: string, small: boolean): string {
	const c = INTER_GLYPHS.C;
	const plus = INTER_GLYPHS['+'];
	if (small) {
		return renderTextPath('C+', { capHeight: 12.2, cx, cy, fill: color, tracking: -2, maxWidth: 19 });
	}
	const plusScale = 0.50;
	const plusGap = 4;
	const firstPlusX = c.x2 + 6;
	const secondPlusX = firstPlusX + plus.adv * plusScale + plusGap;
	const plusY = 50 - 50 * plusScale; // centered vertically against C's x-midline
	const totalMinX = c.x1;
	const totalMaxX = secondPlusX + plus.x2 * plusScale;
	const inkCx = (totalMinX + totalMaxX) / 2;
	const inkCy = (c.y1 + c.y2) / 2;
	const scale = 78 / 100;
	return `<g transform="translate(${cx} ${cy}) scale(${scale.toFixed(5)}) translate(${(-inkCx).toFixed(2)} ${(-inkCy).toFixed(2)})" fill="${color}">
		<path d="${c.d}"/>
		<path d="${plus.d}" transform="translate(${firstPlusX.toFixed(1)} ${plusY.toFixed(1)}) scale(${plusScale})"/>
		<path d="${plus.d}" transform="translate(${secondPlusX.toFixed(1)} ${plusY.toFixed(1)}) scale(${plusScale})"/>
	</g>`;
}

// Large optical `C#` (authoritative C + balanced #).
function renderCsharpMark(cx: number, cy: number, color: string, small: boolean): string {
	if (small) {
		return renderTextPath('C#', { capHeight: 12.2, cx, cy, fill: color, tracking: -1, maxWidth: 19 });
	}
	const c = INTER_GLYPHS.C;
	const hash = INTER_GLYPHS['#'];
	const hScale = 0.68;
	const hX = c.x2 + 6;
	const hY = 50 - 50 * hScale;
	const inkCx = (c.x1 + hX + hash.x2 * hScale) / 2;
	const inkCy = (c.y1 + c.y2) / 2;
	const scale = 78 / 100;
	return `<g transform="translate(${cx} ${cy}) scale(${scale.toFixed(5)}) translate(${(-inkCx).toFixed(2)} ${(-inkCy).toFixed(2)})" fill="${color}">
		<path d="${c.d}"/>
		<path d="${hash.d}" transform="translate(${hX.toFixed(1)} ${hY.toFixed(1)}) scale(${hScale})"/>
	</g>`;
}

// Large optical master (256x256 viewBox -> 48, 64, 96, 128, 256 px).
function renderLargeSvg(spec: FileIconSpec): string {
	if (spec.kind === 'workspace') {
		const sheetPath = 'M34 6 H166 L222 62 V250 H34 Z';
		const foldPath = 'M166 6 V62 H222 Z';
		return `<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">
			<defs>
				<linearGradient id="wsPaper" x1="0" y1="0" x2="0" y2="1">
					<stop offset="0%" stop-color="#252A34"/>
					<stop offset="100%" stop-color="#1B1F27"/>
				</linearGradient>
				<linearGradient id="wsFold" x1="0" y1="1" x2="1" y2="0">
					<stop offset="0%" stop-color="#3A4252"/>
					<stop offset="100%" stop-color="#272D38"/>
				</linearGradient>
				<linearGradient id="wsShadow" x1="0" y1="0" x2="0" y2="1">
					<stop offset="0%" stop-color="#000000" stop-opacity="0.30"/>
					<stop offset="100%" stop-color="#000000" stop-opacity="0"/>
				</linearGradient>
			</defs>
			<rect x="34" y="250" width="188" height="4" fill="#000000" fill-opacity="0.22"/>
			<path d="${sheetPath}" fill="url(#wsPaper)" stroke="#556072" stroke-width="2.2" stroke-linejoin="miter"/>
			<rect x="166" y="62" width="55" height="10" fill="url(#wsShadow)"/>
			<path d="${foldPath}" fill="url(#wsFold)" stroke="#556072" stroke-width="2" stroke-linejoin="miter"/>
			<rect x="52" y="42" width="8" height="140" rx="1" fill="#FF5C1F"/>
			<rect x="68" y="42" width="46" height="140" rx="1" fill="#2E3543" stroke="#424C5E" stroke-width="1.5"/>
			<rect x="76" y="56" width="30" height="6" rx="1" fill="#94A3B8"/>
			<rect x="76" y="72" width="22" height="6" rx="1" fill="#64748B"/>
			<rect x="82" y="88" width="24" height="6" rx="1" fill="#64748B"/>
			<rect x="76" y="104" width="28" height="6" rx="1" fill="#64748B"/>
			<rect x="122" y="76" width="82" height="96" rx="1" fill="#2E3543" stroke="#424C5E" stroke-width="1.5"/>
			<rect x="132" y="92" width="46" height="7" rx="1" fill="#FF8454"/>
			<rect x="132" y="110" width="58" height="7" rx="1" fill="#7D899C"/>
			<rect x="132" y="128" width="38" height="7" rx="1" fill="#64748B"/>
			<rect x="132" y="146" width="50" height="7" rx="1" fill="#64748B"/>
			${renderTuckedCornerMark(162, 188, 46, 8, true)}
		</svg>`;
	}

	const sheetPath = 'M34 6 H166 L222 62 V250 H34 Z';
	const foldPath = 'M166 6 V62 H222 Z';

	return `<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">
		<defs>
			<linearGradient id="paperGrad" x1="0" y1="0" x2="0" y2="1">
				<stop offset="0%" stop-color="#FFFFFF"/>
				<stop offset="100%" stop-color="#F3F5F8"/>
			</linearGradient>
			<linearGradient id="foldGrad" x1="0" y1="1" x2="1" y2="0">
				<stop offset="0%" stop-color="#FFFFFF"/>
				<stop offset="100%" stop-color="#DCE2EB"/>
			</linearGradient>
			<linearGradient id="foldShadow" x1="0" y1="0" x2="0" y2="1">
				<stop offset="0%" stop-color="#0F172A" stop-opacity="0.13"/>
				<stop offset="100%" stop-color="#0F172A" stop-opacity="0"/>
			</linearGradient>
		</defs>
		<rect x="34" y="250" width="188" height="4" fill="#0F172A" fill-opacity="0.10"/>
		<path d="${sheetPath}" fill="url(#paperGrad)" stroke="#BAC2CE" stroke-width="2" stroke-linejoin="miter"/>
		<rect x="166" y="62" width="55" height="11" fill="url(#foldShadow)"/>
		<path d="${foldPath}" fill="url(#foldGrad)" stroke="#BAC2CE" stroke-width="2" stroke-linejoin="miter"/>
		${renderLargeEmblem(spec)}
		${renderTuckedCornerMark(162, 188, 46, 8, true)}
	</svg>`;
}

function renderLargeEmblem(spec: FileIconSpec): string {
	const cx = 128;
	const cy = 124;

	switch (spec.kind) {
		case 'default':
			return [
				'<rect x="64" y="76" width="88" height="13" rx="1" fill="#A0A8B5"/>',
				'<rect x="64" y="108" width="60" height="13" rx="1" fill="#B4BCC7"/>',
				'<rect x="64" y="140" width="120" height="13" rx="1" fill="#A0A8B5"/>',
				'<rect x="64" y="172" width="74" height="13" rx="1" fill="#B4BCC7"/>',
			].join('');
		case 'badge': {
			const len = [...spec.largeGlyph].length;
			const capHeight = len === 1 ? 92 : len === 2 ? 74 : len === 3 ? 56 : len === 4 ? 44 : 38;
			const tracking = spec.largeGlyph === '{}' ? 14 : len >= 4 ? 2 : 3;
			return renderTextPath(spec.largeGlyph, {
				capHeight,
				cx,
				cy,
				fill: spec.accent,
				tracking,
				maxWidth: 142,
			});
		}
		case 'cpp':
			return renderCppMark(cx, cy, spec.accent, false);
		case 'csharp':
			return renderCsharpMark(cx, cy, spec.accent, false);
		case 'css':
			return renderArchitecturalHash(cx, cy, 108, spec.accent);
		case 'html':
			return renderArchitecturalCodeTags(cx, cy, 128, true, spec.accent);
		case 'go':
			return `<g fill="${spec.accent}">
				<rect x="52" y="105" width="26" height="6" rx="1"/>
				<rect x="46" y="121" width="28" height="6" rx="1"/>
				<rect x="56" y="137" width="18" height="6" rx="1"/>
				${renderTextPath('GO', { capHeight: 62, cx: 142, cy, fill: spec.accent, tracking: 3, skewX: -10 })}
			</g>`;
		case 'python':
			return renderTwoTonePython(cx, cy, 78, spec.accent, spec.secondaryAccent ?? spec.accent);
		case 'markdown':
			return [
				`<rect x="62" y="84" width="132" height="80" rx="4" fill="none" stroke="${spec.accent}" stroke-width="6.5"/>`,
				renderTextPath('M↓', { capHeight: 46, cx, cy, fill: spec.accent, tracking: 10 }),
			].join('');
		case 'shell':
			return [
				`<rect x="68" y="76" width="120" height="96" rx="3" fill="${spec.accent}"/>`,
				'<polygon points="88,104 114,124 88,144 88,133 100,124 88,115" fill="#FFFFFF"/>',
				'<rect x="122" y="138" width="38" height="9" rx="1" fill="#FFFFFF"/>',
			].join('');
		case 'powershell':
			return [
				`<rect x="68" y="76" width="120" height="96" rx="3" fill="${spec.accent}"/>`,
				renderTextPath('PS>', { capHeight: 38, cx, cy, fill: '#FFFFFF', tracking: 4, maxWidth: 96 }),
			].join('');
		case 'gear':
			return `<g transform="translate(${cx} ${cy})" fill="${spec.accent}" fill-rule="evenodd">
				<path d="${buildGearPath(54, 38, 17)}"/>
			</g>`;
		case 'orbit':
			return `<g transform="translate(${cx} ${cy})" fill="none" stroke="${spec.accent}" stroke-width="5.5">
				<ellipse rx="56" ry="21"/>
				<ellipse rx="56" ry="21" transform="rotate(60)"/>
				<ellipse rx="56" ry="21" transform="rotate(120)"/>
				<circle r="9.5" fill="${spec.accent}" stroke="none"/>
			</g>`;
		case 'diamond':
			return `<g transform="translate(${cx} ${cy})">
				<polygon points="-28,-40 28,-40 50,-10 0,46 -50,-10" fill="${spec.accent}"/>
				<polygon points="-28,-40 28,-40 16,-10 -16,-10" fill="#D44F4F"/>
				<polygon points="-50,-10 -16,-10 0,46" fill="#9E2727"/>
				<polygon points="50,-10 16,-10 0,46" fill="#902222"/>
				<polygon points="-50,-10 -28,-40 -16,-10" fill="#DF6868"/>
				<polygon points="50,-10 28,-40 16,-10" fill="#B03030"/>
			</g>`;
		case 'chevron':
			return `<g transform="translate(${cx} ${cy + 6})">
				<polygon points="-56,-44 -34,-44 0,14 34,-44 56,-44 0,50" fill="${spec.accent}"/>
				<polygon points="-34,-44 -14,-44 0,-18 14,-44 34,-44 0,14" fill="#34495E"/>
			</g>`;
		case 'containers':
			return `<g transform="translate(${cx} ${cy + 4})">
				<rect x="-52" y="10" width="104" height="22" rx="1.5" fill="${spec.accent}"/>
				<rect x="-42" y="-16" width="24" height="22" rx="1.5" fill="${spec.accent}"/>
				<rect x="-12" y="-16" width="24" height="22" rx="1.5" fill="${spec.accent}"/>
				<rect x="18" y="-16" width="24" height="22" rx="1.5" fill="${spec.accent}"/>
				<rect x="-12" y="-42" width="24" height="22" rx="1.5" fill="#4D90D6"/>
				<rect x="18" y="-42" width="24" height="22" rx="1.5" fill="#4D90D6"/>
			</g>`;
		case 'database':
			return `<g transform="translate(${cx} ${cy})">
				<ellipse cx="0" cy="-32" rx="46" ry="14" fill="#3A8CA3"/>
				<path d="M-46 -32 V-10 C-46 -2 -25 4 0 4 C25 4 46 -2 46 -10 V-32 C46 -24 25 -18 0 -18 C-25 -18 -46 -24 -46 -32 Z" fill="${spec.accent}"/>
				<path d="M-46 -2 V18 C-46 26 -25 32 0 32 C25 32 46 26 46 18 V-2 C46 6 25 12 0 12 C-25 12 -46 6 -46 -2 Z" fill="${spec.accent}"/>
				<path d="M-46 26 V44 C-46 52 -25 58 0 58 C25 58 46 52 46 44 V26 C46 34 25 40 0 40 C-25 40 -46 34 -46 26 Z" fill="${spec.accent}"/>
			</g>`;
		case 'planet':
			return `<g transform="translate(${cx} ${cy})">
				<circle cx="-4" cy="4" r="42" fill="${spec.accent}"/>
				<circle cx="12" cy="-12" r="12" fill="#FFFFFF"/>
				<circle cx="42" cy="-38" r="11" fill="${spec.accent}"/>
			</g>`;
		case 'dart':
			return `<g transform="translate(${cx} ${cy})">
				<polygon points="-48,-12 0,-48 48,0 24,36 -22,36" fill="${spec.accent}"/>
				<polygon points="-48,-12 -14,-12 24,36 -22,36" fill="#12568A"/>
				<polygon points="-14,-12 0,-48 48,0 14,0" fill="#3FA3DF"/>
			</g>`;
		case 'zig':
			return `<g transform="translate(${cx} ${cy})">
				<polygon points="-44,-44 44,-44 44,-24 -12,24 44,24 44,44 -44,44 -44,24 12,-24 -44,-24" fill="${spec.accent}"/>
			</g>`;
		case 'workspace':
			return '';
	}
}

// Small optical master (32x32 viewBox -> pixel-aligned for 16, 20, 24, 32 px BMP DIBs).
function renderSmallSvg(spec: FileIconSpec): string {
	if (spec.kind === 'workspace') {
		return `<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32">
			<path d="M4.5 1.5 H21 L27.5 8 V30.5 H4.5 Z" fill="#1F242D" stroke="#6E7A8C" stroke-width="1.5" stroke-linejoin="miter"/>
			<path d="M21 1.5 V8 H27.5 Z" fill="#374050" stroke="#6E7A8C" stroke-width="1.3" stroke-linejoin="miter"/>
			<rect x="7" y="7" width="2.2" height="17" fill="#FF5C1F"/>
			<rect x="10.5" y="7" width="5" height="17" fill="#374151"/>
			<rect x="17" y="11" width="7" height="9" fill="#374151"/>
			${renderTuckedCornerMark(18.5, 21.5, 7, 1.4, false)}
		</svg>`;
	}

	const sheetPath = 'M4.5 1.5 H21 L27.5 8 V30.5 H4.5 Z';
	return `<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32">
		<path d="${sheetPath}" fill="#FFFFFF" stroke="#9AA3B0" stroke-width="1.5" stroke-linejoin="miter"/>
		<path d="M21 1.5 V8 H27.5 Z" fill="#DCE2EB" stroke="#9AA3B0" stroke-width="1.3" stroke-linejoin="miter"/>
		${renderSmallEmblem(spec)}
		${renderTuckedCornerMark(18.5, 21.5, 7, 1.4, false)}
	</svg>`;
}

function renderSmallEmblem(spec: FileIconSpec): string {
	const cx = 15.5;
	const cy = 15.5;

	switch (spec.kind) {
		case 'default':
			return [
				'<rect x="7.5" y="9" width="11" height="2.2" fill="#9AA3B0"/>',
				'<rect x="7.5" y="13.5" width="16" height="2.2" fill="#AEB6C2"/>',
				'<rect x="7.5" y="18" width="10" height="2.2" fill="#9AA3B0"/>',
			].join('');
		case 'badge':
		case 'markdown': {
			const chars = [...spec.smallGlyph];
			const capHeight = chars.length === 1 ? 13 : chars.length === 2 ? 11.2 : 9.6;
			return renderTextPath(spec.smallGlyph, {
				capHeight,
				cx,
				cy,
				fill: spec.accent,
				tracking: chars.length >= 3 ? 2 : 3,
				maxWidth: 18,
			});
		}
		case 'cpp':
			return renderCppMark(cx, cy, spec.accent, true);
		case 'csharp':
			return renderCsharpMark(cx, cy, spec.accent, true);
		case 'css':
			return renderArchitecturalHash(cx, cy, 14.5, spec.accent);
		case 'html':
			return renderArchitecturalCodeTags(cx, cy, 18, false, spec.accent);
		case 'go':
			return renderTextPath('GO', { capHeight: 11, cx, cy, fill: spec.accent, tracking: 2, skewX: -9, maxWidth: 18 });
		case 'python':
			return renderTwoTonePython(cx, cy, 11.5, spec.accent, spec.secondaryAccent ?? spec.accent);
		case 'shell':
			return [
				`<rect x="7" y="9" width="17" height="13" rx="1" fill="${spec.accent}"/>`,
				'<polygon points="10,12 14,15.5 10,19 10,17.2 12,15.5 10,13.8" fill="#FFFFFF"/>',
				'<rect x="15" y="17.5" width="6" height="1.8" fill="#FFFFFF"/>',
			].join('');
		case 'powershell':
			return [
				`<rect x="7" y="9" width="17" height="13" rx="1" fill="${spec.accent}"/>`,
				renderTextPath('PS', { capHeight: 8.2, cx, cy, fill: '#FFFFFF', tracking: 1.5, maxWidth: 14.5 }),
			].join('');
		case 'gear':
			return `<g transform="translate(${cx} ${cy})" fill="${spec.accent}" fill-rule="evenodd">
				<path d="${buildGearPath(7.6, 5.3, 2.3)}"/>
			</g>`;
		case 'orbit':
			return `<g transform="translate(${cx} ${cy})" fill="none" stroke="${spec.accent}" stroke-width="1.35">
				<ellipse rx="7.8" ry="3"/>
				<ellipse rx="7.8" ry="3" transform="rotate(60)"/>
				<ellipse rx="7.8" ry="3" transform="rotate(120)"/>
				<circle r="1.6" fill="${spec.accent}" stroke="none"/>
			</g>`;
		case 'diamond':
			return `<polygon points="11.5,10 19.5,10 23,14.5 15.5,22 8,14.5" fill="${spec.accent}"/>`;
		case 'chevron':
			return `<g transform="translate(${cx} ${cy + 1})">
				<polygon points="-7.5,-6 -4.5,-6 0,2 4.5,-6 7.5,-6 0,7" fill="${spec.accent}"/>
				<polygon points="-4.5,-6 -2,-6 0,-2.2 2,-6 4.5,-6 0,2" fill="#34495E"/>
			</g>`;
		case 'containers':
			return `<g transform="translate(${cx} ${cy + 1})">
				<rect x="-7.5" y="1.5" width="15" height="3.2" fill="${spec.accent}"/>
				<rect x="-6" y="-2.5" width="3.4" height="3" fill="${spec.accent}"/>
				<rect x="-1.7" y="-2.5" width="3.4" height="3" fill="${spec.accent}"/>
				<rect x="2.6" y="-2.5" width="3.4" height="3" fill="${spec.accent}"/>
				<rect x="-1.7" y="-6.2" width="3.4" height="3" fill="#4D90D6"/>
				<rect x="2.6" y="-6.2" width="3.4" height="3" fill="#4D90D6"/>
			</g>`;
		case 'database':
			return `<g transform="translate(${cx} ${cy})">
				<ellipse cx="0" cy="-4.5" rx="6.5" ry="2.1" fill="#3A8CA3"/>
				<path d="M-6.5 -4.5 V4.5 C-6.5 5.8 -3.6 6.8 0 6.8 C3.6 6.8 6.5 5.8 6.5 4.5 V-4.5 C6.5 -3.2 3.6 -2.2 0 -2.2 C-3.6 -2.2 -6.5 -3.2 -6.5 -4.5 Z" fill="${spec.accent}"/>
				<path d="M-6.5 -0.2 C-6.5 1 -3.6 2 0 2 C3.6 2 6.5 1 6.5 -0.2" fill="none" stroke="#FFFFFF" stroke-width="1.2"/>
				<path d="M-6.5 2.5 C-6.5 3.7 -3.6 4.7 0 4.7 C3.6 4.7 6.5 3.7 6.5 2.5" fill="none" stroke="#FFFFFF" stroke-width="1.2"/>
			</g>`;
		case 'planet':
			return `<g transform="translate(${cx} ${cy})">
				<circle cx="-1" cy="1" r="6" fill="${spec.accent}"/>
				<circle cx="1.2" cy="-1.2" r="1.8" fill="#FFFFFF"/>
				<circle cx="5.8" cy="-5.2" r="1.8" fill="${spec.accent}"/>
			</g>`;
		case 'dart':
			return `<g transform="translate(${cx} ${cy})">
				<polygon points="-7,-1.5 0,-7 7,0 3.5,5.5 -3.5,5.5" fill="${spec.accent}"/>
				<polygon points="-2,-1.5 0,-7 7,0 2,0" fill="#3FA3DF"/>
			</g>`;
		case 'zig':
			return `<g transform="translate(${cx} ${cy})">
				<polygon points="-6.5,-6.5 6.5,-6.5 6.5,-3.6 -1.5,3.6 6.5,3.6 6.5,6.5 -6.5,6.5 -6.5,3.6 1.5,-3.6 -6.5,-3.6" fill="${spec.accent}"/>
			</g>`;
		case 'workspace':
			return '';
	}
}

const CRC_TABLE = (() => {
	const table = new Uint32Array(256);
	for (let n = 0; n < 256; n++) {
		let c = n;
		for (let k = 0; k < 8; k++) {
			c = (c & 1) ? (0xedb88320 ^ (c >>> 1)) : (c >>> 1);
		}
		table[n] = c >>> 0;
	}
	return table;
})();

function crc32(bytes: Uint8Array): number {
	let crc = 0xffffffff;
	for (let i = 0; i < bytes.length; i++) {
		crc = CRC_TABLE[(crc ^ bytes[i]) & 0xff] ^ (crc >>> 8);
	}
	return (crc ^ 0xffffffff) >>> 0;
}

function pngChunk(type: string, data: Uint8Array): Uint8Array {
	const out = new Uint8Array(12 + data.length);
	const view = new DataView(out.buffer);
	view.setUint32(0, data.length, false);
	for (let i = 0; i < 4; i++) {
		out[4 + i] = type.charCodeAt(i);
	}
	out.set(data, 8);
	view.setUint32(8 + data.length, crc32(out.subarray(4, 8 + data.length)), false);
	return out;
}

// Encodes top-down RGBA pixels as a max-compressed 32-bit RGBA PNG using Sub filtering.
function encodePng(width: number, height: number, rgba: Uint8Array): Uint8Array {
	const ihdr = new Uint8Array(13);
	const ihdrView = new DataView(ihdr.buffer);
	ihdrView.setUint32(0, width, false);
	ihdrView.setUint32(4, height, false);
	ihdr[8] = 8; // bit depth
	ihdr[9] = 6; // RGBA

	const rowBytes = width * 4;
	const filtered = new Uint8Array((1 + rowBytes) * height);
	for (let y = 0; y < height; y++) {
		const src = y * rowBytes;
		const dst = y * (1 + rowBytes);
		filtered[dst] = 1; // Sub filter
		for (let x = 0; x < rowBytes; x++) {
			const left = x >= 4 ? rgba[src + x - 4] : 0;
			filtered[dst + 1 + x] = (rgba[src + x] - left) & 0xff;
		}
	}

	const idat = new Uint8Array(deflateSync(filtered, { level: 9 }));
	const signature = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
	const chunks = [signature, pngChunk('IHDR', ihdr), pngChunk('IDAT', idat), pngChunk('IEND', new Uint8Array(0))];
	const total = chunks.reduce((sum, c) => sum + c.length, 0);
	const out = new Uint8Array(total);
	let offset = 0;
	for (const chunk of chunks) {
		out.set(chunk, offset);
		offset += chunk.length;
	}
	return out;
}

// Encodes top-down RGBA pixels into a 32-bit bottom-up BGRA BITMAPINFOHEADER + XOR + 1-bpp AND mask.
function encodeBmpFrame(width: number, height: number, rgba: Uint8Array): Uint8Array {
	const pixelBytes = width * height * 4;
	const maskStride = Math.ceil(width / 32) * 4;
	const maskBytes = maskStride * height;
	const buf = new Uint8Array(40 + pixelBytes + maskBytes);
	const view = new DataView(buf.buffer);

	view.setUint32(0, 40, true); // biSize
	view.setInt32(4, width, true);
	view.setInt32(8, height * 2, true); // XOR + AND combined height
	view.setUint16(12, 1, true); // biPlanes
	view.setUint16(14, 32, true); // biBitCount
	view.setUint32(16, 0, true); // BI_RGB
	view.setUint32(20, pixelBytes, true);

	for (let y = 0; y < height; y++) {
		const srcRow = (height - 1 - y) * width * 4;
		const dstRow = 40 + y * width * 4;
		const maskRow = 40 + pixelBytes + y * maskStride;
		for (let x = 0; x < width; x++) {
			const s = srcRow + x * 4;
			const d = dstRow + x * 4;
			const a = rgba[s + 3];
			buf[d] = rgba[s + 2]; // B
			buf[d + 1] = rgba[s + 1]; // G
			buf[d + 2] = rgba[s]; // R
			buf[d + 3] = a; // A
			if (a < 128) {
				buf[maskRow + (x >> 3)] |= 1 << (7 - (x & 7));
			}
		}
	}
	return buf;
}

function dibPayloadToPng(payload: Uint8Array, width: number, height: number): Uint8Array {
	const rgba = new Uint8Array(width * height * 4);
	for (let y = 0; y < height; y++) {
		const srcRow = 40 + (height - 1 - y) * width * 4;
		const dstRow = y * width * 4;
		for (let x = 0; x < width; x++) {
			const s = srcRow + x * 4;
			const d = dstRow + x * 4;
			rgba[d] = payload[s + 2];
			rgba[d + 1] = payload[s + 1];
			rgba[d + 2] = payload[s];
			rgba[d + 3] = payload[s + 3];
		}
	}
	return encodePng(width, height, rgba);
}

interface EncodedFrame {
	width: number;
	height: number;
	payload: Uint8Array;
}

function encodeIco(frames: readonly EncodedFrame[]): Uint8Array {
	const headerSize = 6 + frames.length * 16;
	const totalPayload = frames.reduce((sum, f) => sum + f.payload.length, 0);
	const out = new Uint8Array(headerSize + totalPayload);
	const view = new DataView(out.buffer);

	view.setUint16(0, 0, true);
	view.setUint16(2, 1, true);
	view.setUint16(4, frames.length, true);

	let offset = headerSize;
	for (let i = 0; i < frames.length; i++) {
		const frame = frames[i];
		const entryOffset = 6 + i * 16;
		out[entryOffset] = frame.width === 256 ? 0 : frame.width;
		out[entryOffset + 1] = frame.height === 256 ? 0 : frame.height;
		out[entryOffset + 2] = 0;
		out[entryOffset + 3] = 0;
		view.setUint16(entryOffset + 4, 1, true);
		view.setUint16(entryOffset + 6, 32, true);
		view.setUint32(entryOffset + 8, frame.payload.length, true);
		view.setUint32(entryOffset + 12, offset, true);
		out.set(frame.payload, offset);
		offset += frame.payload.length;
	}
	return out;
}

async function loadResvg(): Promise<ResvgConstructor> {
	const target = process.env.RESVG_MODULE ?? '@resvg/resvg-js';
	try {
		const mod = await import(target);
		return mod.Resvg;
	} catch {
		throw new Error(
			`Cannot load @resvg/resvg-js (${target}). Install @resvg/resvg-js in a scratch directory and set RESVG_MODULE=<path>.`,
		);
	}
}

function buildPreviewSvg(outDir: string, theme: 'light' | 'dark'): string {
	const previewSizes = [16, 24, 32, 48, 128] as const;
	const cols = 4;
	const cellW = 368;
	const cellH = 196;
	const pad = 28;
	const rows = Math.ceil(FILE_ICONS.length / cols);
	const width = pad * 2 + cols * cellW;
	const height = pad * 2 + 56 + rows * cellH;
	const bg = theme === 'light' ? '#FFFFFF' : '#191919';
	const cardBg = theme === 'light' ? '#F8FAFC' : '#23252A';
	const cardStroke = theme === 'light' ? '#E2E8F0' : '#32363F';
	const textColor = theme === 'light' ? '#0F172A' : '#E2E8F0';
	const subColor = theme === 'light' ? '#64748B' : '#94A3B8';

	const items: string[] = [];
	for (let i = 0; i < FILE_ICONS.length; i++) {
		const spec = FILE_ICONS[i];
		const col = i % cols;
		const row = Math.floor(i / cols);
		const x = pad + col * cellW;
		const y = pad + 56 + row * cellH;
		const entries = parseIcoDirectory(readFileSync(join(outDir, `${spec.name}.ico`)));
		const bySize = new Map(entries.map(e => [e.width, e]));

		items.push(`<rect x="${x}" y="${y}" width="${cellW - 14}" height="${cellH - 14}" rx="10" fill="${cardBg}" stroke="${cardStroke}" stroke-width="1"/>`);
		items.push(`<text x="${x + 14}" y="${y + 24}" font-family="Segoe UI, sans-serif" font-size="14" font-weight="600" fill="${textColor}">${spec.name}.ico</text>`);

		let cursorX = x + 16;
		for (const sz of previewSizes) {
			const entry = bySize.get(sz)!;
			const pngBytes = entry.format === 'png' ? entry.payload : dibPayloadToPng(entry.payload, sz, sz);
			const b64 = Buffer.from(pngBytes).toString('base64');
			const imgY = y + 32 + (128 - sz) / 2;
			items.push(`<image x="${cursorX}" y="${imgY}" width="${sz}" height="${sz}" href="data:image/png;base64,${b64}"/>`);
			items.push(`<text x="${cursorX + sz / 2}" y="${y + 174}" text-anchor="middle" font-family="Consolas, monospace" font-size="10" fill="${subColor}">${sz}</text>`);
			cursorX += sz + (sz >= 48 ? 14 : 11);
		}
	}

	return `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">
		<rect width="${width}" height="${height}" fill="${bg}"/>
		<text x="${pad}" y="${pad + 26}" font-family="Segoe UI, sans-serif" font-size="22" font-weight="700" fill="${textColor}">RSCode Win32 File Icons — ${theme.toUpperCase()} Explorer Audit (${FILE_ICONS.length} icons decoded directly from .ico frames)</text>
		${items.join('')}
	</svg>`;
}

async function main() {
	const Resvg = await loadResvg();
	const outDir = join(import.meta.dir, '../../icons/win32');
	mkdirSync(outDir, { recursive: true });

	let totalBytes = 0;
	let maxBytes = 0;
	for (const spec of FILE_ICONS) {
		const smallSvg = renderSmallSvg(spec);
		const largeSvg = renderLargeSvg(spec);
		const frames: EncodedFrame[] = [];

		for (const size of WIN32_ICON_SIZES) {
			const svg = SMALL_OPTICAL_SIZES.has(size) ? smallSvg : largeSvg;
			const rendered = new Resvg(svg, { fitTo: { mode: 'width', value: size } }).render();
			if (rendered.width !== size || rendered.height !== size) {
				throw new Error(`Expected ${size}x${size} for ${spec.name}, got ${rendered.width}x${rendered.height}`);
			}
			const payload = BMP_ICON_SIZES.has(size)
				? encodeBmpFrame(size, size, rendered.pixels)
				: encodePng(size, size, rendered.pixels);
			frames.push({ width: size, height: size, payload });
		}

		const ico = encodeIco(frames);
		parseIcoDirectory(ico);
		writeFileSync(join(outDir, `${spec.name}.ico`), ico);
		totalBytes += ico.length;
		maxBytes = Math.max(maxBytes, ico.length);
	}
	console.log(`wrote ${FILE_ICONS.length} icons to ${outDir} (${(totalBytes / 1024).toFixed(1)} KiB total, max ${(maxBytes / 1024).toFixed(1)} KiB)`);

	const previewFlag = process.argv.indexOf('--preview');
	if (previewFlag >= 0) {
		const previewDir = process.argv[previewFlag + 1];
		if (!previewDir) {
			throw new Error('--preview requires an output directory argument');
		}
		mkdirSync(previewDir, { recursive: true });
		for (const theme of ['light', 'dark'] as const) {
			const svg = buildPreviewSvg(outDir, theme);
			const rendered = new Resvg(svg).render();
			const outFile = join(previewDir, `preview-${theme}.png`);
			writeFileSync(outFile, encodePng(rendered.width, rendered.height, rendered.pixels));
			console.log(`wrote ${outFile}`);
		}
	}
}

if (import.meta.main) {
	await main();
}

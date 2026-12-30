; RSCode's user and system installers, from upstream build/win32/code.iss.
; Built by port/tools/windows/user-setup for one packaged architecture.
; RS.Code (the fork) has its own AppIds, so it installs beside the original RSCode and never over it.
#if InstallTarget == "system"
  #define SetupName "SystemSetup"
  #define PathFlags "; Flags: preservestringtype"
  #define AppId Arch == "arm64" ? "{{080A94CC-1435-4054-90AA-35A3A199D706}" : "{{1AAE3DB6-F7D4-47C5-8607-DD5FFCD64454}"
  #define EnvKey "System\CurrentControlSet\Control\Session Manager\Environment"
  #define OwnershipKey "Software\" + NameShort + "\SystemSetup"
#else
  #define SetupName "UserSetup"
  #define PathFlags ""
  #define AppId Arch == "arm64" ? "{{12FE98AC-EC6F-420F-906D-A46B97CD24D7}" : "{{C233764C-E0B9-4718-AA74-24C29D6CBA29}"
  #define EnvKey "Environment"
#endif
#define RegValueName NameShort

[Setup]
AppId={#AppId}
AppName={#NameLong}
AppVerName={#NameLong} {#Version}
AppPublisher={#NameLong}
AppPublisherURL=https://github.com/dyeabel/RS.Code
AppSupportURL=https://github.com/dyeabel/RS.Code/issues
AppUpdatesURL=https://github.com/dyeabel/RS.Code/releases
DefaultGroupName={#NameLong}
AllowNoIcons=yes
OutputDir={#OutputDir}
OutputBaseFilename={#NameShort}{#SetupName}-{#Arch}-{#Version}
Compression=lzma2
SolidCompression=yes
SetupIconFile={#RepoDir}\port\AppIcon.ico
UninstallDisplayIcon={app}\{#ApplicationName}.exe
#if InstallTarget == "system"
UninstallDisplayName={#NameLong} {#Version} (All Users)
#endif
ChangesEnvironment=true
ChangesAssociations=true
MinVersion=10.0
SourceDir={#SourceDir}
AppVersion={#Version}
VersionInfoVersion={#RawVersion}
ArchitecturesAllowed={#Arch == "arm64" ? "arm64" : "x64compatible and not arm64"}
ArchitecturesInstallIn64BitMode={#Arch == "arm64" ? "arm64" : "x64compatible"}
WizardStyle=modern
WizardImageFile={#RepoDir}\port\assets\wizard.bmp
WizardSmallImageFile={#RepoDir}\port\assets\wizard-small.bmp
WizardImageStretch=yes
DisableWelcomePage=no
CloseApplications=force
DefaultDirName={autopf}\{#NameLong}
PrivilegesRequired={#InstallTarget == "system" ? "admin" : "lowest"}
LicenseFile={#RepoDir}\LICENSE.txt

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl,{#Upstream}\build\win32\i18n\messages.en.isl"

#if InstallTarget == "user"
[UninstallDelete]
Type: filesandordirs; Name: "{app}\bin"
#endif

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "addcontextmenufiles"; Description: "{cm:AddContextMenuFiles,{#NameShort}}"; GroupDescription: "{cm:Other}"; Flags: unchecked
Name: "addcontextmenufolders"; Description: "{cm:AddContextMenuFolders,{#NameShort}}"; GroupDescription: "{cm:Other}"; Flags: unchecked
Name: "associatewithfiles"; Description: "{cm:AssociateWithFiles,{#NameShort}}"; GroupDescription: "{cm:Other}"
Name: "addtopath"; Description: "{cm:AddToPath}"; GroupDescription: "{cm:Other}"
#if InstallTarget == "user"
Name: "runcode"; Description: "{cm:RunAfter,{#NameShort}}"; GroupDescription: "{cm:Other}"; Check: WizardSilent
#endif

[Files]
Source: "*"; Excludes: "\resources\app\product.json,\bin\rscode-register.*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#ProductFile}"; DestDir: "{app}\resources\app"; Flags: ignoreversion

[Icons]
Name: "{group}\{#NameLong}"; Filename: "{app}\{#ApplicationName}.exe"
Name: "{autodesktop}\{#NameLong}"; Filename: "{app}\{#ApplicationName}.exe"; Tasks: desktopicon

#if InstallTarget == "user"
[Run]
Filename: "{app}\{#ApplicationName}.exe"; Description: "{cm:LaunchProgram,{#NameLong}}"; Tasks: runcode; Flags: nowait postinstall; Check: WizardSilent
Filename: "{app}\{#ApplicationName}.exe"; Description: "{cm:LaunchProgram,{#NameLong}}"; Flags: nowait postinstall; Check: not WizardSilent
#endif

#define FileIconDir "{app}\resources\app\resources\win32"
#define FileAssociation(str Extension, str FileType, str IconName, int AlwaysShowExt = 0) \
  'Root: HKA; Subkey: "Software\Classes\.' + Extension + '"; ValueType: none; Flags: uninsdeletekeyifempty; Tasks: associatewithfiles' + NewLine + \
  'Root: HKA; Subkey: "Software\Classes\.' + Extension + '\OpenWithProgids"; ValueType: string; ValueName: "' + RegValueName + '.' + Extension + '"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associatewithfiles' + NewLine + \
  'Root: HKA; Subkey: "Software\Classes\' + RegValueName + '.' + Extension + '"; ValueType: string; ValueName: ""; ValueData: "{cm:SourceFile,' + FileType + '}"; Flags: uninsdeletekey; Tasks: associatewithfiles' + NewLine + \
  (AlwaysShowExt ? 'Root: HKA; Subkey: "Software\Classes\' + RegValueName + '.' + Extension + '"; ValueType: string; ValueName: "AlwaysShowExt"; ValueData: ""; Flags: uninsdeletekey; Tasks: associatewithfiles' + NewLine : '') + \
  'Root: HKA; Subkey: "Software\Classes\' + RegValueName + '.' + Extension + '\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "' + FileIconDir + '\' + IconName + '.ico,0"; Tasks: associatewithfiles' + NewLine + \
  'Root: HKA; Subkey: "Software\Classes\' + RegValueName + '.' + Extension + '\shell\open"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\' + ApplicationName + '.exe"""; Tasks: associatewithfiles' + NewLine + \
  'Root: HKA; Subkey: "Software\Classes\' + RegValueName + '.' + Extension + '\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\' + ApplicationName + '.exe"" ""%1"""; Tasks: associatewithfiles' + NewLine + \
  'Root: HKA; Subkey: "Software\' + RegValueName + '\Capabilities\FileAssociations"; ValueType: string; ValueName: ".' + Extension + '"; ValueData: "' + RegValueName + '.' + Extension + '"; Flags: uninsdeletevalue; Tasks: associatewithfiles'

[Registry]
Root: HKA; Subkey: "Software\Classes\*\shell\{#RegValueName}"; ValueType: expandsz; ValueName: ""; ValueData: "{cm:OpenWithCodeContextMenu,{#NameShort}}"; Tasks: addcontextmenufiles; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\*\shell\{#RegValueName}"; ValueType: expandsz; ValueName: "Icon"; ValueData: "{app}\{#ApplicationName}.exe"; Tasks: addcontextmenufiles
Root: HKA; Subkey: "Software\Classes\*\shell\{#RegValueName}\command"; ValueType: expandsz; ValueName: ""; ValueData: """{app}\{#ApplicationName}.exe"" ""%1"""; Tasks: addcontextmenufiles
Root: HKA; Subkey: "Software\Classes\directory\shell\{#RegValueName}"; ValueType: expandsz; ValueName: ""; ValueData: "{cm:OpenWithCodeContextMenu,{#NameShort}}"; Tasks: addcontextmenufolders; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\directory\shell\{#RegValueName}"; ValueType: expandsz; ValueName: "Icon"; ValueData: "{app}\{#ApplicationName}.exe"; Tasks: addcontextmenufolders
Root: HKA; Subkey: "Software\Classes\directory\shell\{#RegValueName}\command"; ValueType: expandsz; ValueName: ""; ValueData: """{app}\{#ApplicationName}.exe"" ""%V"""; Tasks: addcontextmenufolders
Root: HKA; Subkey: "Software\Classes\directory\background\shell\{#RegValueName}"; ValueType: expandsz; ValueName: ""; ValueData: "{cm:OpenWithCodeContextMenu,{#NameShort}}"; Tasks: addcontextmenufolders; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\directory\background\shell\{#RegValueName}"; ValueType: expandsz; ValueName: "Icon"; ValueData: "{app}\{#ApplicationName}.exe"; Tasks: addcontextmenufolders
Root: HKA; Subkey: "Software\Classes\directory\background\shell\{#RegValueName}\command"; ValueType: expandsz; ValueName: ""; ValueData: """{app}\{#ApplicationName}.exe"" ""%V"""; Tasks: addcontextmenufolders
Root: HKA; Subkey: "Software\Classes\Drive\shell\{#RegValueName}"; ValueType: expandsz; ValueName: ""; ValueData: "{cm:OpenWithCodeContextMenu,{#NameShort}}"; Tasks: addcontextmenufolders; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Drive\shell\{#RegValueName}"; ValueType: expandsz; ValueName: "Icon"; ValueData: "{app}\{#ApplicationName}.exe"; Tasks: addcontextmenufolders
Root: HKA; Subkey: "Software\Classes\Drive\shell\{#RegValueName}\command"; ValueType: expandsz; ValueName: ""; ValueData: """{app}\{#ApplicationName}.exe"" ""%V"""; Tasks: addcontextmenufolders
Root: HKA; Subkey: "Software\{#RegValueName}"; ValueType: none; Flags: uninsdeletekeyifempty
#if InstallTarget == "system"
; Remember the appended text, including whether we added its separator.
Root: HKA; Subkey: "{#OwnershipKey}"; ValueType: string; ValueName: "PathSuffix"; ValueData: "{code:RecordedSuffix|{app}\bin}"; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: addtopath; Check: NeedsAddToPath(ExpandConstant('{app}\bin'))
#endif
Root: HKA; Subkey: "{#EnvKey}"; ValueType: expandsz; ValueName: "Path"; ValueData: "{code:AddToPath|{app}\bin}"; Tasks: addtopath; Check: NeedsAddToPath(ExpandConstant('{app}\bin')){#PathFlags}
; App Paths: the Run dialog and Explorer's address bar find the app by name.
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#ApplicationName}.exe"; ValueType: string; ValueName: ""; ValueData: "{app}\{#ApplicationName}.exe"; Flags: uninsdeletekey
; Registered Applications & Capabilities: exposes the app and its per-language ProgIDs in Windows Settings -> Default apps.
Root: HKA; Subkey: "Software\{#RegValueName}\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#NameLong}"; Flags: uninsdeletekey; Tasks: associatewithfiles
Root: HKA; Subkey: "Software\{#RegValueName}\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "{#NameLong}"; Tasks: associatewithfiles
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#RegValueName}"; ValueData: "Software\{#RegValueName}\Capabilities"; Flags: uninsdeletevalue; Tasks: associatewithfiles
; Per-extension file associations and per-language DefaultIcon bindings (generated from port/tools/windows/file-associations.ts).
#emit FileAssociation("ascx", "ASCX", "xml")
#emit FileAssociation("asp", "ASP", "html")
#emit FileAssociation("aspx", "ASPX", "html")
#emit FileAssociation("bash", "Bash", "shell")
#emit FileAssociation("bash_login", "Bash Login", "shell", 1)
#emit FileAssociation("bash_logout", "Bash Logout", "shell", 1)
#emit FileAssociation("bash_profile", "Bash Profile", "shell", 1)
#emit FileAssociation("bashrc", "Bash RC", "shell", 1)
#emit FileAssociation("bib", "BibTeX", "default")
#emit FileAssociation("bowerrc", "Bower RC", "bower", 1)
#emit FileAssociation("c", "C", "c")
#emit FileAssociation("c++", "C++", "cpp")
#emit FileAssociation("cc", "C++", "cpp")
#emit FileAssociation("cfg", "Configuration", "config")
#emit FileAssociation("cjs", "JavaScript", "javascript")
#emit FileAssociation("clj", "Clojure", "default")
#emit FileAssociation("cljs", "ClojureScript", "default")
#emit FileAssociation("cljx", "CLJX", "default")
#emit FileAssociation("clojure", "Clojure", "default")
#emit FileAssociation("cls", "LaTeX", "default")
#emit FileAssociation("cmake", "CMake", "default")
#emit FileAssociation("code-workspace", "Code Workspace", "workspace")
#emit FileAssociation("coffee", "CoffeeScript", "default")
#emit FileAssociation("config", "Configuration", "config")
#emit FileAssociation("containerfile", "Containerfile", "docker")
#emit FileAssociation("cpp", "C++", "cpp")
#emit FileAssociation("cs", "C#", "csharp")
#emit FileAssociation("cshtml", "CSHTML", "html")
#emit FileAssociation("csproj", "C# Project", "xml")
#emit FileAssociation("css", "CSS", "css")
#emit FileAssociation("csv", "Comma Separated Values", "default")
#emit FileAssociation("csx", "C# Script", "csharp")
#emit FileAssociation("ctp", "CakePHP Template", "default")
#emit FileAssociation("cts", "TypeScript", "typescript")
#emit FileAssociation("cxx", "C++", "cpp")
#emit FileAssociation("dart", "Dart", "dart")
#emit FileAssociation("diff", "Diff", "default")
#emit FileAssociation("dockerfile", "Dockerfile", "docker")
#emit FileAssociation("dot", "Dot", "default")
#emit FileAssociation("dtd", "Document Type Definition", "xml")
#emit FileAssociation("editorconfig", "Editor Config", "config", 1)
#emit FileAssociation("edn", "Extensible Data Notation", "default")
#emit FileAssociation("env", "Environment", "config", 1)
#emit FileAssociation("erb", "Ruby", "ruby")
#emit FileAssociation("eyaml", "Hiera Eyaml", "yaml")
#emit FileAssociation("eyml", "Hiera Eyaml", "yaml")
#emit FileAssociation("fs", "F#", "default")
#emit FileAssociation("fsi", "F# Signature", "default")
#emit FileAssociation("fsscript", "F# Script", "default")
#emit FileAssociation("fsx", "F# Script", "default")
#emit FileAssociation("gemspec", "Gemspec", "ruby")
#emit FileAssociation("gitattributes", "Git Attributes", "config", 1)
#emit FileAssociation("gitconfig", "Git Config", "config", 1)
#emit FileAssociation("gitignore", "Git Ignore", "config", 1)
#emit FileAssociation("go", "Go", "go")
#emit FileAssociation("gradle", "Gradle", "default")
#emit FileAssociation("groovy", "Groovy", "default")
#emit FileAssociation("h", "C Header", "c")
#emit FileAssociation("h++", "C++ Header", "cpp")
#emit FileAssociation("handlebars", "Handlebars", "default")
#emit FileAssociation("hbs", "Handlebars", "default")
#emit FileAssociation("hh", "C++ Header", "cpp")
#emit FileAssociation("hpp", "C++ Header", "cpp")
#emit FileAssociation("htm", "HTML", "html")
#emit FileAssociation("html", "HTML", "html")
#emit FileAssociation("hxx", "C++ Header", "cpp")
#emit FileAssociation("ini", "INI", "config")
#emit FileAssociation("ipynb", "Jupyter", "python")
#emit FileAssociation("jade", "Jade", "jade")
#emit FileAssociation("jav", "Java", "java")
#emit FileAssociation("java", "Java", "java")
#emit FileAssociation("js", "JavaScript", "javascript")
#emit FileAssociation("jscsrc", "JSCS RC", "javascript", 1)
#emit FileAssociation("jshintrc", "JSHint RC", "javascript", 1)
#emit FileAssociation("jshtm", "JavaScript HTML Template", "html")
#emit FileAssociation("json", "JSON", "json")
#emit FileAssociation("json5", "JSON5", "json")
#emit FileAssociation("jsonc", "JSON with Comments", "json")
#emit FileAssociation("jsp", "Java Server Pages", "html")
#emit FileAssociation("jsx", "JavaScript", "react")
#emit FileAssociation("kt", "Kotlin", "kotlin")
#emit FileAssociation("kts", "Kotlin Script", "kotlin")
#emit FileAssociation("less", "LESS", "less")
#emit FileAssociation("log", "Log file", "default")
#emit FileAssociation("lua", "Lua", "lua")
#emit FileAssociation("m", "Objective C", "default")
#emit FileAssociation("makefile", "Makefile", "default")
#emit FileAssociation("markdown", "Markdown", "markdown")
#emit FileAssociation("md", "Markdown", "markdown")
#emit FileAssociation("mdoc", "MDoc", "markdown")
#emit FileAssociation("mdown", "Markdown", "markdown")
#emit FileAssociation("mdtext", "Markdown", "markdown")
#emit FileAssociation("mdtxt", "Markdown", "markdown")
#emit FileAssociation("mdwn", "Markdown", "markdown")
#emit FileAssociation("mdx", "MDX", "markdown")
#emit FileAssociation("mjs", "JavaScript", "javascript")
#emit FileAssociation("mk", "Makefile", "default")
#emit FileAssociation("mkd", "Markdown", "markdown")
#emit FileAssociation("mkdn", "Markdown", "markdown")
#emit FileAssociation("ml", "OCaml", "default")
#emit FileAssociation("mli", "OCaml", "default")
#emit FileAssociation("mts", "TypeScript", "typescript")
#emit FileAssociation("nix", "Nix", "nix")
#emit FileAssociation("npmignore", "NPM Ignore", "config", 1)
#emit FileAssociation("php", "PHP", "php")
#emit FileAssociation("phtml", "PHP HTML", "html")
#emit FileAssociation("pl", "Perl", "default")
#emit FileAssociation("pl6", "Perl 6", "default")
#emit FileAssociation("plist", "Properties file", "config")
#emit FileAssociation("pm", "Perl Module", "default")
#emit FileAssociation("pm6", "Perl 6 Module", "default")
#emit FileAssociation("pod", "Perl POD", "default")
#emit FileAssociation("pp", "Perl", "default")
#emit FileAssociation("profile", "Profile", "shell", 1)
#emit FileAssociation("properties", "Properties", "config")
#emit FileAssociation("ps1", "PowerShell", "powershell")
#emit FileAssociation("psd1", "PowerShell Module Manifest", "powershell")
#emit FileAssociation("psgi", "Perl CGI", "default")
#emit FileAssociation("psm1", "PowerShell Module", "powershell")
#emit FileAssociation("pug", "Pug", "jade")
#emit FileAssociation("py", "Python", "python")
#emit FileAssociation("pyi", "Python", "python")
#emit FileAssociation("r", "R", "default")
#emit FileAssociation("rb", "Ruby", "ruby")
#emit FileAssociation("rhistory", "R History", "shell", 1)
#emit FileAssociation("rprofile", "R Profile", "shell", 1)
#emit FileAssociation("rs", "Rust", "rust")
#emit FileAssociation("rst", "Restructured Text", "default")
#emit FileAssociation("rt", "Rich Text", "default")
#emit FileAssociation("sass", "Sass", "sass")
#emit FileAssociation("scss", "Sass", "sass")
#emit FileAssociation("sh", "SH", "shell")
#emit FileAssociation("shtml", "SHTML", "html")
#emit FileAssociation("sql", "SQL", "sql")
#emit FileAssociation("svelte", "Svelte", "svelte")
#emit FileAssociation("svg", "SVG", "default")
#emit FileAssociation("swift", "Swift", "swift")
#emit FileAssociation("t", "Perl", "default")
#emit FileAssociation("tex", "LaTeX", "default")
#emit FileAssociation("toml", "Toml", "toml")
#emit FileAssociation("ts", "TypeScript", "typescript")
#emit FileAssociation("tsx", "TypeScript", "react")
#emit FileAssociation("txt", "Text", "default")
#emit FileAssociation("vb", "Visual Basic", "default")
#emit FileAssociation("vue", "VUE", "vue")
#emit FileAssociation("wxi", "WiX Include", "default")
#emit FileAssociation("wxl", "WiX Localization", "default")
#emit FileAssociation("wxs", "WiX", "default")
#emit FileAssociation("xaml", "XAML", "xml")
#emit FileAssociation("xhtml", "HTML", "html")
#emit FileAssociation("xml", "XML", "xml")
#emit FileAssociation("yaml", "Yaml", "yaml")
#emit FileAssociation("yml", "Yaml", "yaml")
#emit FileAssociation("zig", "Zig", "zig")
#emit FileAssociation("zsh", "ZSH", "shell")

[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Manifest: String;
  Product: AnsiString;
  Size: Integer;
begin
  Result := '';
  // Read the chosen destination so aliases of an occupied folder see the same manifest.
  Manifest := ExpandConstant('{app}\resources\app\product.json');
  if not FileExists(Manifest) and not FileExists(ExpandConstant('{app}\{#ApplicationName}.exe')) and
    not FileExists(ExpandConstant('{app}\unins000.dat')) then exit;
  // Both setup versions write the target as a top-level field, including legacy UserSetup.
  if FileSize(Manifest, Size) and (Size <= 65536) then
    if LoadStringFromFile(Manifest, Product) and
      (Pos(#10#9 + '"target": "{#InstallTarget}"', Product) > 0) then exit;
  Result := 'Choose a separate folder. This folder already contains a different or unrecognized RSCode installation.';
end;

#if InstallTarget == "system"
function PathSuffix(Existing, Entry: String): String;
begin
  Result := Entry;
  if (Existing <> '') and (Existing[Length(Existing)] <> ';') then Result := ';' + Entry;
end;

function RecordedSuffix(Entry: String): String;
var
  Existing: String;
begin
  RegQueryStringValue(HKA, '{#EnvKey}', 'Path', Existing);
  Result := PathSuffix(Existing, Entry);
end;
#else
// https://stackoverflow.com/a/23838239/261019
procedure Explode(var Dest: TArrayOfString; Text: String; Separator: String);
var
  i, p: Integer;
begin
  i := 0;
  repeat
    SetArrayLength(Dest, i+1);
    p := Pos(Separator,Text);
    if p > 0 then begin
      Dest[i] := Copy(Text, 1, p-1);
      Text := Copy(Text, p + Length(Separator), Length(Text));
      i := i + 1;
    end else begin
      Dest[i] := Text;
      Text := '';
    end;
  until Length(Text)=0;
end;
#endif

function NeedsAddToPath(VSCode: string): boolean;
var
  OrigPath: string;
begin
  if not RegQueryStringValue(HKA, '{#EnvKey}', 'Path', OrigPath)
  then begin
    Result := {#InstallTarget == "user" ? "True" : "False"};
    exit;
  end;
#if InstallTarget == "system"
  if Pos(';', VSCode) > 0 then begin Result := False; exit; end;
  VSCode := Lowercase(VSCode);
  OrigPath := Lowercase(OrigPath);
#endif
  Result := Pos(';' + VSCode + ';', ';' + OrigPath + ';') = 0;
end;

function AddToPath(VSCode: string): string;
var
  OrigPath: string;
begin
  RegQueryStringValue(HKA, '{#EnvKey}', 'Path', OrigPath);

#if InstallTarget == "system"
  Result := OrigPath + PathSuffix(OrigPath, VSCode);
#else
  if (Length(OrigPath) > 0) and (OrigPath[Length(OrigPath)] = ';') then
    Result := OrigPath + VSCode
  else
    Result := OrigPath + ';' + VSCode
#endif
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Path: string;
  VSCodePath: string;
#if InstallTarget == "system"
  Suffix: String;
#else
  Parts: TArrayOfString;
  NewPath: String;
#endif
  i: Integer;
begin
  if CurUninstallStep <> usUninstall then begin
    exit;
  end;
  if not RegQueryStringValue(HKA, '{#EnvKey}', 'Path', Path)
  then begin
    exit;
  end;
  VSCodePath := ExpandConstant('{app}\bin');
#if InstallTarget == "system"
  if not RegQueryStringValue(HKA, '{#OwnershipKey}', 'PathSuffix', Suffix) then exit;
  if (Suffix <> VSCodePath) and (Suffix <> ';' + VSCodePath) then exit;
  Path := ';' + Path + ';';
  i := Pos(';' + Lowercase(VSCodePath) + ';', Lowercase(Path));
  if i = 0 then exit;
  if i + Length(VSCodePath) + 1 < Length(Path) then
    Delete(Path, i + 1, Length(VSCodePath) + 1)
  else // The final component can be removed without losing any original separators.
    Delete(Path, i + 1 - (Length(Suffix) - Length(VSCodePath)), Length(Suffix));
  // RegWriteStringValue keeps REG_EXPAND_SZ when it already exists.
  RegWriteStringValue(HKA, '{#EnvKey}', 'Path', Copy(Path, 2, Length(Path) - 2));
#else
  NewPath := '';
  Explode(Parts, Path, ';');
  for i:=0 to GetArrayLength(Parts)-1 do begin
    if CompareText(Parts[i], VSCodePath) <> 0 then begin
      NewPath := NewPath + Parts[i];

      if i < GetArrayLength(Parts) - 1 then begin
        NewPath := NewPath + ';';
      end;
    end;
  end;
  RegWriteExpandStringValue(HKA, '{#EnvKey}', 'Path', NewPath);
#endif
end;

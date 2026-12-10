#define AppVersion GetEnv("WIREMANN_APP_VERSION")
#define OutputBaseFilename GetEnv("WIREMANN_OUTPUT_BASE_FILENAME")

[Setup]
AppName=Wiremann
AppPublisher=Wiremann
AppPublisherURL=https://github.com/wiremann/wiremann
AppVersion={#AppVersion}
WizardStyle=modern
DefaultDirName={autopf}\Wiremann
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\wiremann.exe
Compression=lzma2
SolidCompression=yes
OutputDir=Output
OutputBaseFilename={#OutputBaseFilename}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardSmallImageFile=SmallImage.png
WizardImageFile=LargeImage.png
LicenseFile=..\..\LICENSE
DisableWelcomePage=no

[Files]
Source: "..\..\target\x86_64-pc-windows-msvc\release\wiremann.exe"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\Wiremann"; Filename: "{app}\wiremann.exe"
Name: "{autodesktop}\Wiremann"; Filename: "{app}\wiremann.exe"

[Run]
Filename: "{app}\wiremann.exe"; Description: "Launch Wiremann"; Flags: postinstall nowait skipifsilent

using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Net.Http;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows.Forms;
using Microsoft.Win32;
using Microsoft.Win32.SafeHandles;

[assembly:AssemblyVersion("0.3.3.0")]
[assembly:AssemblyFileVersion("0.3.3.0")]
[assembly:AssemblyTitle("Pavlov Commons community launcher")]
[assembly:AssemblyProduct("Pavlov Commons community tools")]

namespace PavlovCommons {
    static class Program {
        internal static readonly JavaScriptSerializer Json = new JavaScriptSerializer { MaxJsonLength = 2000000 };
        internal static string BuildJson() { using (var r = new StreamReader(Assembly.GetExecutingAssembly().GetManifestResourceStream("legacy-build.json"))) return r.ReadToEnd(); }
        internal static string ManagedRoot { get { return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "PavlovCommons", "PlayerTools"); } }
        [STAThread] static int Main(string[] args) {
            try {
                System.Net.ServicePointManager.SecurityProtocol=System.Net.SecurityProtocolType.Tls12;
                if (args.Contains("--self-test")) { CommunityTests.Run(); GameBuilds.Test(); WorkshopTests.Run(); WorkshopSearch.Test(); WorkshopHistoryClient.Test(); return SelfTests.Run(); }
                if(args.Contains("--verify-original-build")) {
                    var offset=Array.IndexOf(args,"--verify-original-build");GameBuilds.RegisterOriginal(args[offset+2],args[offset+1]);return 0;
                }
                if(args.Contains("--verify-update22")) {
                    var folder=args.SkipWhile(x=>x!="--verify-update22").Skip(1).First();
                    GameBuilds.Register22(folder);return 0;
                }
                if(args.Contains("--workshop-fetch")) {
                    var map=new WorkshopMap {Id=MapLibrary.Id(args.SkipWhile(x=>x!="--workshop-fetch").Skip(1).First())};
                    MapLibrary.Refresh(map).GetAwaiter().GetResult();if(map.Availability!="metadata available")throw new IOException("Map metadata is unavailable.");
                    var cacheRoot=args.Contains("--history-cache")?args.SkipWhile(x=>x!="--history-cache").Skip(1).First():null;
                    WorkshopHistoryClient.Fetch(map,true,cacheRoot).GetAwaiter().GetResult();
                    File.WriteAllText(args.SkipWhile(x=>x!="--output").Skip(1).First(),Program.Json.Serialize(map),Encoding.UTF8);return 0;
                }
                if (args.Contains("--workshop-search")) {
                    var query=args.SkipWhile(x=>x!="--workshop-search").Skip(1).First();var pageNumber=args.Contains("--page")?Int32.Parse(args.SkipWhile(x=>x!="--page").Skip(1).First()):1;var page=WorkshopSearch.Find(query,pageNumber).GetAwaiter().GetResult();
                    File.WriteAllText(args.SkipWhile(x=>x!="--output").Skip(1).First(),Program.Json.Serialize(page),Encoding.UTF8);return 0;
                }
                if (args.Contains("--workshop-check")) {
                    var map=new WorkshopMap {Id=MapLibrary.Id(args.SkipWhile(x=>x!="--workshop-check").Skip(1).First())};
                    MapLibrary.Refresh(map).GetAwaiter().GetResult();
                    File.WriteAllText(args.SkipWhile(x=>x!="--output").Skip(1).First(),Program.Json.Serialize(map),Encoding.UTF8);return 0;
                }
                if (args.Contains("--scan")) {
                    string output = args.SkipWhile(x => x != "--output").Skip(1).FirstOrDefault();
                    if (output == null) throw new ArgumentException("--scan requires --output");
                    var checks=Inspector.Scan(null, CancellationToken.None); foreach(var c in checks)c.Detail=Redact(c.Detail);
                    File.WriteAllText(output, Program.Json.Serialize(checks), Encoding.UTF8); return 0;
                }
                Application.EnableVisualStyles(); Application.SetCompatibleTextRenderingDefault(false);
                Application.Run(new PlayerApp()); return 0;
            } catch (Exception e) { if(args.Contains("--verify-original-build")||args.Contains("--verify-update22")||args.Contains("--self-test")||args.Contains("--scan")||args.Contains("--workshop-check")||args.Contains("--workshop-search")||args.Contains("--workshop-fetch")){Console.Error.WriteLine(e.Message);return 1;}MessageBox.Show(e.Message, "Pavlov Commons setup", MessageBoxButtons.OK, MessageBoxIcon.Error); return 1; }
        }
        internal static string Redact(string value) {
            value = Regex.Replace(value, @"[A-Za-z]:\\[^\r\n\""<>]+", "<local-path>");
            foreach (var root in new [] { Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), Path.GetTempPath() }.OrderByDescending(x => x.Length))
                if (!String.IsNullOrEmpty(root)) value = Regex.Replace(value, Regex.Escape(root), "<private-path>", RegexOptions.IgnoreCase);
            value = Regex.Replace(value, @"[A-Za-z]:\\[^\r\n\""<>]+", "<local-path>");
            value = Regex.Replace(value, @"\b\d{17}\b", "<account-id>");
            value = Regex.Replace(value, @"[\w.+-]+@[\w.-]+\.[A-Za-z]{2,}", "<email>");
            value = Regex.Replace(value, @"(?i)(token|password|authorization|code)\s*[:=]\s*\S+", "$1=<redacted>");
            return value;
        }
    }
    public class Check { public string Item; public string Status; public string Detail; public Check(string item,string status,string detail) { Item=item;Status=status;Detail=detail; } }
    static class LegacyLaunch {
        internal static bool Allowed() {
            var config=(Dictionary<string,object>)Program.Json.DeserializeObject(Program.BuildJson());
            var capabilities=(Dictionary<string,object>)config["capabilities"];
            var launch=(Dictionary<string,object>)capabilities["clientLaunch"];
            return Convert.ToString(launch["status"])=="live-tested";
        }
        internal static string Fingerprint(string path) { using(var sha=SHA256.Create())using(var stream=File.OpenRead(path)) return BitConverter.ToString(sha.ComputeHash(stream)).Replace("-","").ToLowerInvariant(); }
        internal static void RequireHash(string path,string expected) { if(Fingerprint(path)!=expected)throw new IOException("Original Update 28 file differs: "+Path.GetFileName(path)+". Obtain the exact original files through Steam; no file will be replaced."); }
        internal static ProcessStartInfo StartInfo(string directory) {
            var info=new ProcessStartInfo(Path.Combine(directory,"Pavlov-Win64-Shipping.exe")){WorkingDirectory=directory,UseShellExecute=false};
            foreach(var name in new[]{"SteamAppId","SteamGameId","SteamOverlayGameId"})info.EnvironmentVariables[name]="555160";
            return info;
        }
        internal static void Start(string root) {
            if(!Allowed())throw new InvalidOperationException("Client launch verification gate is closed.");
            if(!Process.GetProcessesByName("steam").Any())throw new InvalidOperationException("Start Steam and sign into the account which owns Pavlov first.");
            if(Process.GetProcessesByName("Pavlov-Win64-Shipping").Any())throw new InvalidOperationException("Pavlov is already running.");
            var bin=Path.Combine(Path.GetFullPath(root),"Pavlov","Binaries","Win64");
            RequireHash(Path.Combine(bin,"Pavlov-Win64-Shipping.exe"),"46c115f1b065f34e11a3edbc9b966fe4a3092d60ed6bd04afc48389dd51e8b9c");
            RequireHash(Path.Combine(bin,"steam_api64.dll"),"a178f19a516023efc3cc30b1e90fbeda838d08d4f1fa006b895608d67fa60eac");
            Process.Start(StartInfo(bin));
        }
    }
    static class Inspector {
        [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true)] static extern SafeFileHandle CreateFile(string name,uint access,uint share,IntPtr security,uint creation,uint flags,IntPtr template);
        [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true)] static extern uint GetFinalPathNameByHandle(SafeFileHandle file,StringBuilder path,uint size,uint flags);
        internal static string ActualDirectory(string path) {
            using(var handle=CreateFile(path,0,7,IntPtr.Zero,3,0x02000000,IntPtr.Zero)) {
                if(handle.IsInvalid)return null;var buffer=new StringBuilder(32768);var size=GetFinalPathNameByHandle(handle,buffer,(uint)buffer.Capacity,0);
                if(size==0||size>=buffer.Capacity)return null;var value=buffer.ToString();return value.StartsWith(@"\\?\")?value.Substring(4):value;
            }
        }
        internal static string SteamPath() {
            try { using(var k=Registry.CurrentUser.OpenSubKey(@"Software\Valve\Steam")) { var p=k==null?null:k.GetValue("SteamPath") as string; if(!String.IsNullOrEmpty(p)&&File.Exists(Path.Combine(p,"steam.exe"))) return Path.GetFullPath(p); } } catch {}
            return null;
        }
        internal static List<string> Libraries(string steam) {
            var paths=new List<string>(); if(steam==null) return paths; paths.Add(steam);
            var f=Path.Combine(steam,"steamapps","libraryfolders.vdf");
            if(File.Exists(f)) foreach(Match m in Regex.Matches(File.ReadAllText(f), "\"path\"\\s*\"([^\"]+)\"")) { var p=m.Groups[1].Value.Replace("\\\\","\\"); if(Path.IsPathRooted(p)&&Directory.Exists(p)&&!paths.Contains(p)) paths.Add(p); }
            return paths;
        }
        internal static List<Check> Scan(string candidate, CancellationToken cancel) {
            var checks=new List<Check>(); var steam=SteamPath(); var libraries=Libraries(steam);
            checks.Add(new Check("Windows platform",Environment.Is64BitOperatingSystem?"x64 detected":"unsupported","The original client requires Windows x64. The wizard does not install or emulate another platform."));
            checks.Add(new Check("Steam",steam==null?"missing":"detected",steam??"Install Steam from store.steampowered.com/about; sign in only in Steam.")); cancel.ThrowIfCancellationRequested();
            bool vr=libraries.Any(p=>File.Exists(Path.Combine(p,"steamapps","appmanifest_250820.acf")));
            checks.Add(new Check("SteamVR",vr?"detected":"missing","Steam app 250820; presence is not proof of a working headset/runtime."));
            var current=libraries.Select(p=>Path.Combine(p,"steamapps","appmanifest_555160.acf")).Where(File.Exists).ToList();
            checks.Add(new Check("Current Pavlov",current.Count>0?"preserved":"not registered",current.Count>0?String.Join("; ",current):"No registered appmanifest found in detected Steam libraries. No game data will be changed."));
            var drive=new DriveInfo(Path.GetPathRoot(Program.ManagedRoot));
            checks.Add(new Check("Management storage",drive.AvailableFreeSpace>=10485760L?"sufficient":"insufficient","Our metadata needs under 10 MB; this is separate from Steam's game staging."));
            string stage=null;if(steam!=null){var candidateStage=Path.Combine(steam,"steamapps","content","app_555160");if(!Directory.Exists(candidateStage))candidateStage=Path.Combine(steam,"steamapps");stage=ActualDirectory(candidateStage);}
            if(stage==null)checks.Add(new Check("Steam depot staging","unknown","Steam staging volume could not be resolved. No game download will be started."));
            else{var gameDrive=new DriveInfo(Path.GetPathRoot(stage));checks.Add(new Check("Steam depot staging",gameDrive.AvailableFreeSpace>=65000000000L?"sufficient budget":"insufficient budget",String.Format("Resolved Steam staging directory: {0}\r\n{1:F1} GiB free. 65 GB is conservative headroom, not a measured minimum. Existing junctions are inspected but never changed.",stage,gameDrive.AvailableFreeSpace/1073741824.0)));}
            bool vc=false; try { using(var k=Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64")) vc=k!=null&&Convert.ToInt32(k.GetValue("Installed",0))==1; } catch {}
            checks.Add(new Check("Shared VC++ x64 runtime",vc?"detected":"not detected","Registry observation only; it does not verify the exact UE4 prerequisite bundle."));
            checks.Add(new Check("UE4 prerequisite bundle","unknown","Original installscript calls UE4PrereqSetup_x64.exe. Complete authenticated content and a verified Steam launch path are required before offering its installer."));
            checks.Add(new Check("Easy Anti-Cheat","unknown","Original EAC product installation has not been verified. No removal, bypass or executable patch is offered."));
            if(candidate!=null) {
                var full=Path.GetFullPath(candidate); int count=Directory.Exists(full)?Directory.GetFiles(full,"*",SearchOption.TopDirectoryOnly).Length:0;
                checks.Add(new Check("Imported local copy","unverified",String.Format("{0} top-level files found at {1}. Files, appmanifest, fingerprints or a depotcache manifest alone do not prove an authenticated complete installation.",count,full)));
                checks.Add(new Check("Import acceptance","blocked","Import is inspection-only until exact content validation AND supported separate-location Steam launch have passed. No files copied."));
            }
            var projectBuild=(Dictionary<string,object>)Program.Json.DeserializeObject(Program.BuildJson());
            var projectClient=(Dictionary<string,object>)projectBuild["client"];
            checks.Add(new Check("Project acquisition verification",Convert.ToString(projectClient["authenticatedAcquisition"]),Convert.ToString(projectClient["acquisitionReason"])+" This is a project test record, not proof of this PC's entitlement or readiness. Target: app 555160 / depot 555161 / manifest 2934106283677526882 / build 8076838."));
            checks.Add(new Check("Separate-location Steam launch","blocked","Main-menu startup passed using a process-local Steam app context. Protected launch, coexistence with current Pavlov and multiplayer remain unverified. Use Launch test for diagnostics only."));
            checks.Add(new Check("Friends session","blocked","Native listen/lobby and same-PC dedicated cross-network joining have not been verified."));
            cancel.ThrowIfCancellationRequested(); return checks;
        }
    }
    sealed class Store {
        readonly string root;
        const string Owner="PavlovCommons.PlayerTools.Schema1";
        readonly string[] files={"state.json","compatibility.json","player-guide.txt"};
        internal Store(string path) { root=Path.GetFullPath(path); }
        void Safe() {
            for(var p=new DirectoryInfo(root); p!=null; p=p.Parent) if(p.Exists&&(p.Attributes&FileAttributes.ReparsePoint)!=0) throw new IOException("Managed path contains a junction/symlink; refusing changes.");
            if(Directory.Exists(root)&&Directory.EnumerateFileSystemEntries(root).Any() && (!File.Exists(Path.Combine(root,".owner"))||File.ReadAllText(Path.Combine(root,".owner"))!=Owner)) throw new IOException("Existing folder is not owned by these tools; refusing changes.");
            foreach(var name in files.Concat(new[]{".owner","settings.json"})) { var p=Path.Combine(root,name); if(File.Exists(p)&&(File.GetAttributes(p)&FileAttributes.ReparsePoint)!=0) throw new IOException("Managed file is a link; refusing changes."); }
        }
        internal void Install(List<Check> checks, bool cancelBeforeCommit) {
            Safe(); var stage=root+".stage-"+Guid.NewGuid().ToString("N"); Directory.CreateDirectory(stage);
            try {
                File.WriteAllText(Path.Combine(stage,"compatibility.json"),Program.BuildJson());
                File.WriteAllText(Path.Combine(stage,"player-guide.txt"),"Launch is blocked until complete entitled acquisition and separate-location Steam launch are live-verified. Keep current Pavlov intact. Use official Steam interfaces; no credentials are requested by these tools.");
                File.WriteAllText(Path.Combine(stage,"state.json"),Program.Json.Serialize(new {schema=1,toolStatus="installed",gameStatus="blocked",ready=false,checkedAtUtc=DateTime.UtcNow.ToString("o"),checks=checks}));
                if(cancelBeforeCommit) throw new OperationCanceledException("Setup cancelled before committing staged tool files.");
                Directory.CreateDirectory(root); File.WriteAllText(Path.Combine(root,".owner"),Owner);
                foreach(var name in files) { var destination=Path.Combine(root,name); var staged=Path.Combine(stage,name); if(File.Exists(destination)) File.Replace(staged,destination,null); else File.Move(staged,destination); }
            } finally { foreach(var name in files) { var p=Path.Combine(stage,name); if(File.Exists(p)) File.Delete(p); } if(Directory.Exists(stage)&&!Directory.EnumerateFileSystemEntries(stage).Any()) Directory.Delete(stage); }
        }
        internal void Remove(bool keepSettings) {
            Safe(); if(!Directory.Exists(root)) return;
            foreach(var name in files.Concat(keepSettings?new string[0]:new[]{"settings.json"})) {var p=Path.Combine(root,name);if(File.Exists(p)) File.Delete(p);}
            if(!keepSettings && File.Exists(Path.Combine(root,".owner")))File.Delete(Path.Combine(root,".owner"));
            // Retained settings and unknown user files stay owned and safe for a later repair.
            if(Directory.EnumerateFileSystemEntries(root).All(p=>Path.GetFileName(p)==".owner")) {File.Delete(Path.Combine(root,".owner"));Directory.Delete(root);}
        }
        internal void Settings(string url) { Safe(); if(!File.Exists(Path.Combine(root,".owner"))) throw new IOException("Run Install Legacy setup first to create managed settings."); File.WriteAllText(Path.Combine(root,"settings.json"),Program.Json.Serialize(new {directory=url})); }
        internal string SavedDirectory() { Safe();var path=Path.Combine(root,"settings.json");if(!File.Exists(path))return null;var settings=Program.Json.DeserializeObject(File.ReadAllText(path)) as Dictionary<string,object>;return settings!=null&&settings.ContainsKey("directory")?settings["directory"] as string:null; }
    }
    sealed class Wizard : Form {
        readonly TextBox results=new TextBox(), directory=new TextBox();
        readonly ProgressBar progress=new ProgressBar(); readonly Button cancel=new Button(), launch=new Button();
        readonly CheckBox retain=new CheckBox(); readonly Store store=new Store(Program.ManagedRoot);
        CancellationTokenSource operation; List<Check> last=new List<Check>();
        public Wizard() {
            Text="Pavlov Commons — Legacy setup preview"; Width=1020;Height=780;MinimumSize=new Size(860,650);Font=new Font("Segoe UI",10);StartPosition=FormStartPosition.CenterScreen;
            var layout=new TableLayoutPanel {Dock=DockStyle.Fill,Padding=new Padding(24),ColumnCount=1,RowCount=7}; Controls.Add(layout);
            layout.RowStyles.Add(new RowStyle(SizeType.Absolute,74));layout.RowStyles.Add(new RowStyle(SizeType.Absolute,52));layout.RowStyles.Add(new RowStyle(SizeType.Absolute,54));layout.RowStyles.Add(new RowStyle(SizeType.Percent,100));layout.RowStyles.Add(new RowStyle(SizeType.Absolute,40));layout.RowStyles.Add(new RowStyle(SizeType.Absolute,55));layout.RowStyles.Add(new RowStyle(SizeType.Absolute,40));
            layout.Controls.Add(new Label {Text="PAVLOV COMMONS / UPDATE 28\nPlayer setup — verification preview",Dock=DockStyle.Fill,Font=new Font("Segoe UI",17,FontStyle.Bold)});
            var actions=new FlowLayoutPanel {Dock=DockStyle.Fill};layout.Controls.Add(actions);
            Add(actions,"Install Legacy",async()=>await Manage(false));Add(actions,"Repair Legacy",async()=>await Manage(true));
            Add(actions,"Remove Legacy",()=>{store.Remove(retain.Checked);Show("Removed tool-managed state. Current Pavlov and inspected legacy copies were not changed. The downloaded portable wizard is yours to retain or delete.");});
            Add(actions,"Inspect local copy",()=>{using(var dialog=new FolderBrowserDialog {Description="Inspect a legitimate local Steam copy. No import or readiness is granted."}) if(dialog.ShowDialog()==DialogResult.OK) Scan(dialog.SelectedPath);});
            var dirs=new FlowLayoutPanel {Dock=DockStyle.Fill}; layout.Controls.Add(dirs);dirs.Controls.Add(new Label{Text="Directory",AutoSize=true,Margin=new Padding(0,8,8,0)});directory.Width=350;directory.Text="http://127.0.0.1:3000";dirs.Controls.Add(directory);Add(dirs,"Find servers",async()=>await Servers());Add(dirs,"Save directory",()=>{ValidDirectory();store.Settings(directory.Text);Show("Directory setting saved.");});
            results.Multiline=true;results.ReadOnly=true;results.ScrollBars=ScrollBars.Vertical;results.Dock=DockStyle.Fill;results.Font=new Font("Consolas",10);layout.Controls.Add(results);
            progress.Dock=DockStyle.Fill;layout.Controls.Add(progress);
            var tools=new FlowLayoutPanel {Dock=DockStyle.Fill};layout.Controls.Add(tools);
            Add(tools,"Recheck",()=>Scan(null));Add(tools,"Export diagnostics",Export);
            Add(tools,"Get Steam",()=>Open("https://store.steampowered.com/about/"));
            Add(tools,"Get SteamVR",()=>{if(MessageBox.Show("Open Steam's own SteamVR installation interface? Steam handles download and consent.","SteamVR",MessageBoxButtons.YesNo)==DialogResult.Yes)Open("steam://install/250820");});
            launch.Text="Launch test";launch.Enabled=LegacyLaunch.Allowed();launch.AutoSize=true;tools.Controls.Add(launch);
            launch.Click+=(s,e)=>{try{if(operation!=null)throw new InvalidOperationException("Wait for the current setup check.");using(var dialog=new FolderBrowserDialog {Description="Select the completed original Steam depot_555161 folder for a launch test."}){var steam=Inspector.SteamPath();if(steam!=null)dialog.SelectedPath=Path.Combine(steam,"steamapps","content","app_555160","depot_555161");if(dialog.ShowDialog()!=DialogResult.OK)return;if(MessageBox.Show("This starts a local launch test using real Steam and the original game DLL. It does not use the EAC bootstrapper. Server joining, protected sessions and player Workshop loading are unverified. Continue?","Update 28 launch test",MessageBoxButtons.YesNo,MessageBoxIcon.Information)!=DialogResult.Yes)return;LegacyLaunch.Start(dialog.SelectedPath);Show("Launch test started. Only main-menu startup has passed; no server connection or match is verified.");}}catch(Exception ex){Show("Launch test failed: "+ex.Message);}};
            var foot=new FlowLayoutPanel {Dock=DockStyle.Fill};layout.Controls.Add(foot);retain.Text="Retain settings on removal";retain.Checked=true;retain.AutoSize=true;foot.Controls.Add(retain);cancel.Text="Cancel setup";cancel.AutoSize=true;cancel.Enabled=false;cancel.Click+=(s,e)=>{if(operation!=null)operation.Cancel();};foot.Controls.Add(cancel);
            try { var saved=store.SavedDirectory();if(saved!=null)directory.Text=saved; } catch(Exception e) {Show("Managed settings were not loaded: "+e.Message);}
            Shown+=(s,e)=>Scan(null);FormClosing+=(s,e)=>{if(operation!=null){operation.Cancel();e.Cancel=true;Show("Cancelling checks; close again after setup stops.");}};
        }
        void Add(FlowLayoutPanel panel,string text,Action action) {var b=new Button {Text=text,AutoSize=true,Height=34,Margin=new Padding(0,0,8,8)};b.Click+=(s,e)=>{try{if(operation!=null){Show("A setup check is running. Cancel it before changing managed state.");return;}action();}catch(Exception ex){Show("Error: "+ex.Message);}};panel.Controls.Add(b);}
        void Show(string value) { results.AppendText(value+Environment.NewLine+Environment.NewLine); }
        async void Scan(string candidate) { if(operation!=null)return;operation=new CancellationTokenSource();cancel.Enabled=true;progress.Style=ProgressBarStyle.Marquee;try {last=await Task.Run(()=>Inspector.Scan(candidate,operation.Token));results.Clear();foreach(var c in last)Show(c.Item+" — "+c.Status+"\r\n"+c.Detail);}catch(OperationCanceledException){Show("Cancelled. No game installed or marked ready.");}catch(Exception e){Show("Inspection error: "+e.Message);}finally{operation=null;cancel.Enabled=false;progress.Style=ProgressBarStyle.Blocks;} }
        async Task Manage(bool repair) {if(operation!=null)return;operation=new CancellationTokenSource();cancel.Enabled=true;progress.Style=ProgressBarStyle.Marquee;try {last=await Task.Run(()=>Inspector.Scan(null,operation.Token));operation.Token.ThrowIfCancellationRequested();store.Install(last,false);Show((repair?"Repair":"Setup")+" rechecked and staged our management files. MULTIPLAYER BLOCKED: protected launch, side-by-side coexistence and joining have not passed. Launch test is a separate main-menu diagnostic. No game files were copied, overwritten or marked ready.");foreach(var c in last)Show(c.Item+" — "+c.Status+"\r\n"+c.Detail);}catch(OperationCanceledException){Show("Cancelled. No installation marked ready.");}catch(Exception e){Show("Setup failed: "+e.Message+". Retry after resolving it; game readiness remains blocked.");}finally{operation=null;cancel.Enabled=false;progress.Style=ProgressBarStyle.Blocks;} }
        Uri ValidDirectory(){Uri u;if(!Uri.TryCreate(directory.Text,UriKind.Absolute,out u)||!String.IsNullOrEmpty(u.UserInfo)||!String.IsNullOrEmpty(u.Query)||!String.IsNullOrEmpty(u.Fragment)||!(u.Scheme=="https"||(u.Scheme=="http"&&u.IsLoopback)))throw new ArgumentException("Use the final HTTPS directory URL (HTTP is allowed only on loopback), without credentials or query strings.");return u;}
        async Task Servers(){try{var u=ValidDirectory();using(var handler=new HttpClientHandler {AllowAutoRedirect=false})using(var http=new HttpClient(handler){Timeout=TimeSpan.FromSeconds(8)}){var response=await http.GetAsync(u.AbsoluteUri.TrimEnd('/')+"/api/servers");response.EnsureSuccessStatusCode();var raw=await response.Content.ReadAsStringAsync();if(raw.Length>1000000)throw new IOException("Directory response too large");var records=Program.Json.DeserializeObject(raw) as object[];if(records==null)throw new IOException("Expected a directory list");Show("Published servers: "+records.Length);foreach(var item in records){var s=(Dictionary<string,object>)item;var telemetry=(Dictionary<string,object>)s["telemetry"];Show(Convert.ToString(s["name"])+" | agent "+s["agentStatus"]+" | game "+s["gameStatus"]+"\r\nTelemetry: "+(Convert.ToString(telemetry["source"])=="simulator"?"SIMULATOR — NO GAME TEST":Convert.ToString(telemetry["source"]))+"\r\nRequired build: "+s["requiredBuild"]);var join=(Dictionary<string,object>)s["join"];Show("Join: "+join["status"]+" — "+join["reason"]);foreach(var map in (object[])s["rotation"]){var m=(Dictionary<string,object>)map;Show("Workshop "+m["id"]+" | "+m["title"]+" | "+m["availability"]+" | "+m["verification"]+"\r\nHost installation: "+(m.ContainsKey("installedOnHost")?m["installedOnHost"]:"unknown")+" | Player installation: "+(m.ContainsKey("installedOnPlayer")?m["installedOnPlayer"]:"unknown")+" | Match load: "+(m.ContainsKey("loadedInMatch")?m["loadedInMatch"]:"not-tested")+"\r\n"+m["url"]);}}}}catch(Exception e){Show("Directory unavailable: "+e.Message);}}
        void Export(){using(var save=new SaveFileDialog {Filter="JSON diagnostics|*.json",FileName="pavlov-commons-diagnostics.json"})if(save.ShowDialog()==DialogResult.OK){var raw=Program.Json.Serialize(new {toolVersion="0.2.1-playtest",ready=false,launch=LegacyLaunch.Allowed()?"main-menu-tested; multiplayer-unverified":"blocked",checks=last.Select(c=>new Check(c.Item,c.Status,Program.Redact(c.Detail))).ToList(),summary=Program.Redact(results.Text)});File.WriteAllText(save.FileName,raw,Encoding.UTF8);Show("Redacted diagnostics exported. Review before sharing.");}}
        static void Open(string url){Process.Start(new ProcessStartInfo(url){UseShellExecute=true});}
    }
    static class SelfTests {
        static void Assert(bool value,string message){if(!value)throw new Exception("Self-test: "+message);}
        internal static int Run(){var parent=Path.Combine(Path.GetTempPath(),"pavlov-installer-test-"+Guid.NewGuid().ToString("N"));Directory.CreateDirectory(parent);var current=Path.Combine(parent,"current-pavlov.sentinel");File.WriteAllText(current,"preserve-me");var root=Path.Combine(parent,"managed");var store=new Store(root);var checks=new List<Check>{new Check("Acquisition","blocked","fixture")};
            try{store.Install(checks,true);throw new Exception("Expected cancellation");}catch(OperationCanceledException){}
            Assert(!Directory.Exists(root),"cancel must not commit state");store.Install(checks,false);Assert(File.ReadAllText(Path.Combine(root,"state.json")).Contains("\"ready\":false"),"file presence must not enable ready");
            store.Settings("http://127.0.0.1:3000");File.Delete(Path.Combine(root,"compatibility.json"));store.Install(checks,false);Assert(File.Exists(Path.Combine(root,"compatibility.json")),"repair restores missing managed metadata");
            File.WriteAllText(Path.Combine(root,"user-note.txt"),"retain unknown file");store.Remove(true);Assert(File.Exists(Path.Combine(root,"settings.json")),"retain settings");Assert(File.Exists(Path.Combine(root,"user-note.txt")),"retain unknown files");Assert(File.ReadAllText(current)=="preserve-me","preserve current install");store.Remove(false);Assert(!File.Exists(Path.Combine(root,"settings.json")),"remove only managed settings when requested");
            var unowned=Path.Combine(parent,"unowned");Directory.CreateDirectory(unowned);File.WriteAllText(Path.Combine(unowned,"state.json"),"not ours");bool refused=false;try{new Store(unowned).Remove(false);}catch(IOException){refused=true;}Assert(refused,"must refuse unowned removal");
            Assert(!Program.Redact(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile)+"\\SecretFolder token=very-private").Contains("very-private"),"redact credentials");
            var launchPlan=LegacyLaunch.StartInfo(Path.Combine(parent,"game"));Assert(!launchPlan.UseShellExecute,"launch must use child-only app context");Assert(launchPlan.EnvironmentVariables["SteamAppId"]=="555160"&&launchPlan.EnvironmentVariables["SteamGameId"]=="555160"&&launchPlan.EnvironmentVariables["SteamOverlayGameId"]=="555160","all Steam context IDs must match Pavlov");Assert(launchPlan.Arguments=="","no anti-cheat or connection overrides");
            var sample=Path.Combine(parent,"original-file.fixture");File.WriteAllText(sample,"original");var digest=LegacyLaunch.Fingerprint(sample);LegacyLaunch.RequireHash(sample,digest);File.WriteAllText(sample,"changed");bool mismatch=false;try{LegacyLaunch.RequireHash(sample,digest);}catch(IOException){mismatch=true;}Assert(mismatch,"modified files must be rejected");Assert(File.ReadAllText(sample)=="changed","launch validation must not replace files");
            File.WriteAllText(Path.Combine(parent,"PASS.txt"),"PASS: cancellation, gated readiness, repair, retention, unowned-folder refusal, current-install preservation, redaction.");
            return 0;
        }
    }
}

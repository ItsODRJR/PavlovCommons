using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace PavlovCommons {
    sealed class GameBuild {
        public string Key,Label,Manifest,Folder,Source;
        public bool CatalogVerified;
        public override string ToString(){return Label;}
    }
    static class GameBuilds {
        internal const string Update22Manifest="5248439082244650066";
        internal const string Update22Exe="2613a4317c149ed5cfa141a5a61ba33282a3513ce397a7cebe5abeff3d2265ad";
        internal const string Update22Steam="f1eb582e607a1e43cdb1654bfb7cb29ad46f6728b3fb89a14f7727e0e8daab69";
        sealed class ManifestFile {public string path {get;set;} public string sha1 {get;set;} public long bytes {get;set;}}
        sealed class ClientManifest {public string manifestId {get;set;} public ManifestFile[] files {get;set;}}
        internal static GameBuild Definition(string key){var value=Defaults().FirstOrDefault(b=>b.Key==key);if(value==null)throw new IOException("Unknown game build.");return value;}
        static string ExeHash(string key){if(key=="update28")return CommunityClient.Original;if(key=="update22")return Update22Exe;if(key=="update21")return "f7f7ff057a4a1ccbb5d4fc6314b43ee60710b2eb63fd41938aad950ef1d778a1";throw new IOException("Unknown game build.");}
        static string SteamHash(string key){if(key=="update22")return Update22Steam;if(key=="update21")return "38f6a1dd1e738e142160322638dae7b88dabcc30eea3f15c58eb08c5341f9b29";throw new IOException("Unknown original-client build.");}
        static ClientManifest Inventory(string key="update22"){Definition(key);using(var stream=typeof(GameBuilds).Assembly.GetManifestResourceStream(key+"-client-manifest.json")){if(stream==null)throw new IOException("This build has no verified file inventory.");using(var reader=new StreamReader(stream))return Program.Json.Deserialize<ClientManifest>(reader.ReadToEnd());}}
        internal static bool Matches(string root,string key){try{return root!=null&&LegacyLaunch.Fingerprint(Path.Combine(CommunityClient.Bin(root),"Pavlov-Win64-Shipping.exe"))==ExeHash(key);}catch{return false;}}
        internal static string Detect(string key){foreach(var library in Inspector.Libraries(Inspector.SteamPath())){var root=Path.Combine(library,"steamapps","content","app_555160","depot_555161");if(Matches(root,key))return root;}return null;}
        internal static void VerifyOriginal(string root,string key,bool hashes){
            var build=Definition(key);
            if(!Matches(root,key))throw new IOException("Choose the original "+build.Label+" download folder.");
            LegacyLaunch.RequireHash(Path.Combine(CommunityClient.Bin(root),"steam_api64.dll"),SteamHash(key));
            var manifest=Inventory(key);if(manifest.manifestId!=build.Manifest)throw new IOException("Unexpected client manifest.");
            var fullRoot=Path.GetFullPath(root)+Path.DirectorySeparatorChar;
            foreach(var entry in manifest.files){var path=Path.GetFullPath(Path.Combine(root,entry.path.Replace('/',Path.DirectorySeparatorChar)));if(!path.StartsWith(fullRoot,StringComparison.OrdinalIgnoreCase))throw new IOException("Invalid manifest path.");var info=new FileInfo(path);if(!info.Exists||info.Length!=entry.bytes)throw new IOException(build.Label+" needs repair: "+entry.path);if(hashes)using(var sha=System.Security.Cryptography.SHA1.Create())using(var file=File.OpenRead(path)){var hash=BitConverter.ToString(sha.ComputeHash(file)).Replace("-","").ToLowerInvariant();if(hash!=entry.sha1)throw new IOException("File differs from Steam's manifest: "+entry.path);}}
            var expected=new System.Collections.Generic.HashSet<string>(manifest.files.Where(f=>f.path.EndsWith(".pak",StringComparison.OrdinalIgnoreCase)).Select(f=>Path.GetFullPath(Path.Combine(root,f.path.Replace('/',Path.DirectorySeparatorChar)))),StringComparer.OrdinalIgnoreCase);
            foreach(var pak in Directory.GetFiles(Path.Combine(root,"Pavlov","Content","Paks"),"*.pak",SearchOption.AllDirectories))if(!expected.Contains(Path.GetFullPath(pak)))throw new IOException("This folder contains maps or game packs from another build. Choose a clean game folder.");
        }
        internal static bool ReadyOriginal(string root,string key){try{var path=Path.Combine(root,"commons-verified-"+key+".json");if(!File.Exists(path))return false;var data=Program.Json.DeserializeObject(File.ReadAllText(path)) as System.Collections.Generic.Dictionary<string,object>;if(data==null||!data.ContainsKey("manifestId")||Convert.ToString(data["manifestId"])!=Definition(key).Manifest)return false;VerifyOriginal(root,key,false);return true;}catch{return false;}}
        internal static void RegisterOriginal(string root,string key){VerifyOriginal(root,key,true);var build=Definition(key);File.WriteAllText(Path.Combine(root,"commons-verified-"+key+".json"),Program.Json.Serialize(new {manifestId=build.Manifest,verifiedUtc=DateTime.UtcNow.ToString("o"),method="All file sizes and SHA1 values match Steam cached manifest; extra game packs refused",launch="not-tested",join="not-tested"}),Encoding.UTF8);build.Folder=Path.GetFullPath(root);Save(build);}
        internal static void Register22(string root){RegisterOriginal(root,"update22");}
        internal static ProcessStartInfo OriginalPlan(string root,string key){Definition(key);return LegacyLaunch.StartInfo(CommunityClient.Bin(root));}
        internal static ProcessStartInfo LaunchOriginal(string root,string key){if(!ReadyOriginal(root,key))throw new IOException("Verify this build's files before the launch test.");ConfigureDirectory(key=="update21"||key=="update22",key=="update22"?Directory22:Directory21);return OriginalPlan(root,key);}
        const string Directory21="http://127.0.0.1:3109";
        const string Directory22="http://127.0.0.1:3111";
        sealed class DirectoryBackup {public string previousLine {get;set;}}
        internal static void ConfigureDirectory(bool enabled,string directory=Directory21){ConfigureDirectoryFile(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"Pavlov","Saved","Config","WindowsNoEditor","Game.ini"),Path.Combine(Root,"update21-directory-backup.json"),enabled,directory);}
        internal static void ConfigureDirectoryFile(string path,string backup,bool enabled,string directory=Directory21){
            var lines=File.Exists(path)?File.ReadAllLines(path).ToList():new System.Collections.Generic.List<string>();
            bool section=false;int entry=-1,end=-1;
            for(int i=0;i<lines.Count;i++){
                var line=lines[i].Trim();
                if(line.StartsWith("[")){if(section)end=i;section=line.Equals("[/Script/Pavlov.PavlovGameInstance]",StringComparison.OrdinalIgnoreCase);if(section)end=lines.Count;}
                if(section&&line.StartsWith("MasterServerUrl=",StringComparison.OrdinalIgnoreCase)){if(entry>=0)throw new IOException("Duplicate master directory settings need review.");entry=i;}
            }
            var current=entry>=0?lines[entry].Substring(lines[entry].IndexOf('=')+1).Trim().Trim('"'):null;
            bool ours=current==Directory21||current==Directory22;
            if(enabled){
                Directory.CreateDirectory(Path.GetDirectoryName(backup));
                if(!ours||!File.Exists(backup))File.WriteAllText(backup,Program.Json.Serialize(new DirectoryBackup {previousLine=ours?null:entry>=0?lines[entry]:null}),Encoding.UTF8);
                if(directory!=Directory21&&directory!=Directory22)throw new IOException("Unsupported local test directory.");
                var setting="MasterServerUrl=\""+directory+"\"";
                if(entry>=0)lines[entry]=setting;
                else if(end>=0)lines.Insert(end,setting);
                else {lines.Add("[/Script/Pavlov.PavlovGameInstance]");lines.Add(setting);}
            }else{
                if(!ours)return;
                var previous=File.Exists(backup)?Program.Json.Deserialize<DirectoryBackup>(File.ReadAllText(backup)).previousLine:null;
                if(previous==null)lines.RemoveAt(entry);else lines[entry]=previous;
            }
            Directory.CreateDirectory(Path.GetDirectoryName(path));File.WriteAllLines(path,lines,Encoding.UTF8);
        }
        internal static readonly string Root=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"PavlovCommons","GameBuilds");
        internal static GameBuild[] Defaults(){return new[]{
            new GameBuild {Key="update28",Label="Update 28 · community playtest",Manifest="2934106283677526882",CatalogVerified=true,Source="https://steamdb.info/patchnotes/8076838/"},
            new GameBuild {Key="update22",Label="Update 22 · November 2019",Manifest=Update22Manifest,CatalogVerified=true,Source="https://steamdb.info/depot/555161/manifests/"},
            new GameBuild {Key="update21",Label="Update 21 · August 2019",Manifest="2742163726686533655",CatalogVerified=true,Source="https://steamdb.info/patchnotes/4125840/"}
        };}
        internal static GameBuild[] Catalog(){
            var builds=Defaults();
            foreach(var build in builds)try {
                var path=Path.Combine(Root,build.Key+".json");if(!File.Exists(path)||new FileInfo(path).Length>16000)continue;
                var saved=Program.Json.Deserialize<GameBuild>(File.ReadAllText(path));
                if(saved.Key!=build.Key)continue;
                if(!build.CatalogVerified&&saved.Manifest!=null){Manifest(saved.Manifest);Uri uri;if(!Uri.TryCreate(saved.Source,UriKind.Absolute,out uri)||uri.Scheme!="https"||uri.UserInfo!="")continue;build.Manifest=saved.Manifest;build.Source=saved.Source;}
                if(saved.Manifest==build.Manifest&&saved.Folder!=null&&Directory.Exists(saved.Folder))build.Folder=saved.Folder;
            }catch { /* A damaged local record cannot open the verification gate. */ }
            return builds;
        }
        internal static void Save(GameBuild build){
            Directory.CreateDirectory(Root);var path=Path.Combine(Root,build.Key+".json");var temp=path+"."+Guid.NewGuid().ToString("N")+".tmp";
            File.WriteAllText(temp,Program.Json.Serialize(build),Encoding.UTF8);
            if(File.Exists(path))File.Replace(temp,path,null);else File.Move(temp,path);
        }
        internal static string Manifest(string value){if(value==null||!System.Text.RegularExpressions.Regex.IsMatch(value,@"^[1-9][0-9]{0,19}$"))throw new ArgumentException("Enter the numeric Steam manifest ID.");return MapLibrary.Id(value);}
        internal static ProcessStartInfo Plan(string tool,GameBuild build,string destination) {
            if(String.IsNullOrEmpty(build.Manifest))throw new IOException("The exact manifest ID is still needed for this build.");
            return new ProcessStartInfo(Path.GetFullPath(tool),"-app 555160 -depot 555161 -manifest "+Manifest(build.Manifest)+" -qr -loginid 554422 -validate -dir "+MapLibrary.Quote(Path.GetFullPath(destination))) {UseShellExecute=false,WorkingDirectory=Path.GetFullPath(destination)};
        }
        internal static string Finish(GameBuild build,string destination,int exitCode) {
            if(exitCode!=0)throw new IOException("Steam download did not finish (exit "+exitCode+"). Check the download window. This build is not installed.");
            var exe=Path.Combine(CommunityClient.Bin(destination),"Pavlov-Win64-Shipping.exe");
            if(!File.Exists(exe))throw new IOException("The download has no expected Pavlov client executable. It has not been marked installed.");
            var hash=LegacyLaunch.Fingerprint(exe);
            if(build.Key=="update28") {
                LegacyLaunch.RequireHash(exe,CommunityClient.Original);
                LegacyLaunch.RequireHash(Path.Combine(CommunityClient.Bin(destination),"steam_api64.dll"),"a178f19a516023efc3cc30b1e90fbeda838d08d4f1fa006b895608d67fa60eac");
            }
            if(build.Key!="update28")RegisterOriginal(destination,build.Key);
            File.WriteAllText(Path.Combine(destination,"commons-download.json"),Program.Json.Serialize(new {buildKey=build.Key,appId="555160",depotId="555161",manifestId=build.Manifest,source=build.Source,catalogVerified=build.CatalogVerified,downloadedUtc=DateTime.UtcNow.ToString("o"),executableSha256=hash,installationLaunchTested=false,multiplayerVerified=false}),Encoding.UTF8);
            return destination;
        }
        internal static void Test() {
            if(OriginalPlan(Path.GetTempPath(),"update21").Arguments!=""||OriginalPlan(Path.GetTempPath(),"update22").Arguments!="")throw new Exception("Original clients must use saved configuration, without the URL-truncating command-line override.");
            var configTest=Path.Combine(Path.GetTempPath(),"commons-directory-"+Guid.NewGuid().ToString("N"));Directory.CreateDirectory(configTest);
            var configPath=Path.Combine(configTest,"Game.ini");var backupPath=Path.Combine(configTest,"backup.json");
            File.WriteAllText(configPath,"[/Script/Pavlov.PavlovGameInstance]\nMasterServerUrl=\"https://example.invalid\"\n[Other]\nKeep=yes\n");
            ConfigureDirectoryFile(configPath,backupPath,true);ConfigureDirectoryFile(configPath,backupPath,true);
            if(!File.ReadAllText(configPath).Contains("MasterServerUrl=\""+Directory21+"\"")||!File.ReadAllText(configPath).Contains("Keep=yes"))throw new Exception("Preserve the quoted URL and unrelated settings.");
            ConfigureDirectoryFile(configPath,backupPath,true,Directory22);
            if(!File.ReadAllText(configPath).Contains("MasterServerUrl=\""+Directory22+"\""))throw new Exception("Update 22 must select its separate local directory.");
            ConfigureDirectoryFile(configPath,backupPath,false);
            if(!File.ReadAllText(configPath).Contains("https://example.invalid")||File.ReadAllText(configPath).Contains(Directory21))throw new Exception("Restore the prior directory when switching builds.");
            if(Inventory("update21").files.Length!=118)throw new Exception("Update 21 must retain its separate manifest inventory.");
            if(Matches(Path.GetTempPath(),"unknown"))throw new Exception("Unknown builds must be refused.");
            var builds=Defaults();if(builds[1].Manifest!=Update22Manifest||Inventory().files.Length!=117)throw new Exception("Update 22 must pin the owner-downloaded manifest and full inventory.");
            bool blocked=false;try{Plan("tool.exe",new GameBuild(),Path.GetTempPath());}catch(IOException){blocked=true;}if(!blocked)throw new Exception("Missing manifest must block acquisition.");
            var plan=Plan("tool.exe",builds[0],Path.Combine(Path.GetTempPath(),"separate build"));
            if(!plan.Arguments.Contains("-depot 555161 -manifest 2934106283677526882")||!plan.Arguments.Contains("-qr -loginid 554422 -validate -dir \"")||plan.UseShellExecute)throw new Exception("Build downloads must use a pinned depot, owner sign-in and isolated destination.");
            blocked=false;try{Manifest("123 -dir C:\\");}catch(ArgumentException){blocked=true;}if(!blocked)throw new Exception("Reject manifest argument injection.");
            blocked=false;try{Finish(builds[1],Path.GetTempPath(),1);}catch(IOException){blocked=true;}if(!blocked)throw new Exception("Failed download must not produce a receipt.");
        }
    }
    sealed class BuildManager:Form {
        readonly ComboBox choices=new ComboBox {DropDownStyle=ComboBoxStyle.DropDownList};
        readonly Label detail=new Label();
        readonly Button download=new Button(),known=new Button(),browse=new Button();
        readonly GameBuild[] builds=GameBuilds.Catalog();
        bool busy;string tool;
        internal string InstalledUpdate28;
        GameBuild Selected {get{return (GameBuild)choices.SelectedItem;}}
        internal BuildManager(int selected) {
            Text="Game builds";ClientSize=new Size(530,350);Font=new Font("Segoe UI",10);StartPosition=FormStartPosition.CenterParent;FormBorderStyle=FormBorderStyle.FixedDialog;MaximizeBox=false;MinimizeBox=false;
            Controls.Add(new Label {Text="Choose your game build",Font=new Font("Segoe UI Semibold",17),Location=new Point(24,20),AutoSize=true});
            choices.SetBounds(24,68,482,30);choices.Items.AddRange(builds);Controls.Add(choices);
            detail.SetBounds(24,112,482,115);Controls.Add(detail);
            download.Text="Download";download.SetBounds(24,238,146,36);Controls.Add(download);
            known.Text="Enter manifest…";known.SetBounds(184,238,155,36);Controls.Add(known);
            browse.Text="SteamDB history";browse.SetBounds(353,238,153,36);Controls.Add(browse);
            var files=new LinkLabel {Text="Open downloads",Location=new Point(24,290),AutoSize=true};Controls.Add(files);files.LinkClicked+=(s,e)=>{Directory.CreateDirectory(GameBuilds.Root);Process.Start(GameBuilds.Root);};
            Controls.Add(new Label {Text="Downloads stay separate. Steam ownership is required.",ForeColor=Color.Gray,Location=new Point(24,322),AutoSize=true});
            choices.SelectedIndexChanged+=(s,e)=>ShowBuild();choices.SelectedIndex=Math.Max(0,Math.Min(builds.Length-1,selected));
            browse.Click+=(s,e)=>Process.Start("https://steamdb.info/depot/555161/manifests/");
            known.Click+=(s,e)=>EnterManifest();download.Click+=async(s,e)=>await Download();
            FormClosing+=(s,e)=>{if(busy){e.Cancel=true;detail.Text="Finish or cancel the download in DepotDownloader’s window first.";}};
            var path=Path.Combine(MapLibrary.Root,"tool.txt");if(File.Exists(path))tool=File.ReadAllText(path).Trim();
        }
        void ShowBuild() {
            var b=Selected;known.Enabled=!busy&&!b.CatalogVerified;download.Enabled=!busy&&b.Manifest!=null;
            detail.Text=b.Key=="update28"?"Update 28 Hotfix 2 · January 24, 2022\nCommunity launch tested locally.\n\nDownloads use your Steam account in DepotDownloader.":b.Label+"\nManifest: "+b.Manifest+"\nOriginal client launch test. Community server discovery and map compatibility are not verified.";
        }
        void EnterManifest() {
            using(var form=new Form {Text="Update 22 manifest",ClientSize=new Size(470,240),Font=Font,StartPosition=FormStartPosition.CenterParent,FormBorderStyle=FormBorderStyle.FixedDialog,MaximizeBox=false,MinimizeBox=false}) {
                form.Controls.Add(new Label {Text="Client depot 555161 manifest ID (not a build ID)",Location=new Point(16,15),AutoSize=true});
                var id=new TextBox {Text=Selected.Manifest??"",Location=new Point(16,43),Width=435};form.Controls.Add(id);
                form.Controls.Add(new Label {Text="Evidence link for the selected release / manifest",Location=new Point(16,86),AutoSize=true});
                var source=new TextBox {Text=Selected.Manifest!=null?Selected.Source:"",Location=new Point(16,114),Width=435};form.Controls.Add(source);
                var ok=new Button {Text="Use manifest",Location=new Point(300,177),Size=new Size(151,34)};form.Controls.Add(ok);form.AcceptButton=ok;
                ok.Click+=(s,e)=>{try{var value=GameBuilds.Manifest(id.Text);Uri uri;if(!Uri.TryCreate(source.Text,UriKind.Absolute,out uri)||uri.Scheme!="https"||uri.UserInfo!="")throw new ArgumentException("Add an HTTPS evidence link.");if(value==GameBuilds.Defaults()[0].Manifest)throw new ArgumentException("That is Update 28’s manifest, not Update 22.");if(value!=Selected.Manifest)Selected.Folder=null;Selected.Manifest=value;Selected.Source=uri.AbsoluteUri;GameBuilds.Save(Selected);form.DialogResult=DialogResult.OK;}catch(Exception ex){MessageBox.Show(form,ex.Message,"Check manifest");}};
                if(form.ShowDialog(this)==DialogResult.OK)ShowBuild();
            }
        }
        async Task Download() {
            if(busy||Selected.Manifest==null)return;
            if(String.IsNullOrEmpty(tool)||!File.Exists(tool))using(var choose=new OpenFileDialog {Title="Choose DepotDownloader.exe from SteamRE’s release",Filter="DepotDownloader|DepotDownloader.exe"}){if(choose.ShowDialog(this)!=DialogResult.OK)return;tool=choose.FileName;Directory.CreateDirectory(MapLibrary.Root);File.WriteAllText(Path.Combine(MapLibrary.Root,"tool.txt"),tool);}
            var build=Selected;busy=true;choices.Enabled=download.Enabled=known.Enabled=browse.Enabled=false;
            var destination=Path.Combine(GameBuilds.Root,build.Key,GameBuilds.Manifest(build.Manifest),DateTime.UtcNow.ToString("yyyyMMddTHHmmss")+"-"+Guid.NewGuid().ToString("N").Substring(0,8));
            try {
                Directory.CreateDirectory(destination);detail.Text="Downloading in DepotDownloader…\nComplete Steam sign-in in its window. The launcher never reads your credentials.\n\nYou can cancel there; partial files will stay separate.";
                int code;using(var process=Process.Start(GameBuilds.Plan(tool,build,destination))){await Task.Run(()=>process.WaitForExit());code=process.ExitCode;}
                var folder=await Task.Run(()=>GameBuilds.Finish(build,destination,code));build.Folder=folder;GameBuilds.Save(build);
                if(build.Key=="update28")InstalledUpdate28=folder;
                detail.Text=build.Key=="update28"?"Update 28 downloaded and verified. Close this window and select Install to prepare your community connection.":"Candidate downloaded. Update 22 launch and server compatibility still need testing. It has not been connected to the community directory.";
            }catch(Exception ex){detail.Text=ex.Message;}finally{busy=false;choices.Enabled=browse.Enabled=true;download.Enabled=true;known.Enabled=!build.CatalogVerified;}
        }
    }
}

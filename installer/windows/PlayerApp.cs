using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Net.Http;
using System.Text;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace PavlovCommons {
    // Local pilot only. Remote routing must get its own reachability/join test.
    static class CommunityClient {
        internal const string Master="http://127.0.0.1:3107";
        internal const string Download="download_depot 555160 555161 2934106283677526882";
        internal const string Original="46c115f1b065f34e11a3edbc9b966fe4a3092d60ed6bd04afc48389dd51e8b9c";
        internal const string Prepared="b1c818da207332bfb9e7b6f2d75a33687d95af485f563e198ca086d1b1fa7392";
        internal const string CopyName="Pavlov-Community-Probe-b1c818da.exe";
        internal static string Bin(string root) { return Path.Combine(root,"Pavlov","Binaries","Win64"); }
        internal static string Detect() {
            foreach(var library in Inspector.Libraries(Inspector.SteamPath())) {
                var root=Path.Combine(library,"steamapps","content","app_555160","depot_555161");
                if(GameBuilds.Matches(root,"update28"))return root;
            }
            return null;
        }
        internal static byte[] Route(byte[] raw) {
            byte[] before=Encoding.Unicode.GetBytes("https://pavlov-ms.vankrupt.com");
            byte[] after=Encoding.Unicode.GetBytes(Master.PadRight(before.Length/2,'/'));
            var output=(byte[])raw.Clone();int count=0;
            for(int i=0;i<=raw.Length-before.Length;i++) {
                if(raw[i]!=before[0])continue;
                int j=1;while(j<before.Length&&raw[i+j]==before[j])j++;
                if(j!=before.Length)continue;
                Array.Copy(after,0,output,i,after.Length);count++;i+=before.Length-1;
            }
            if(count!=2)throw new IOException("This game build is not supported. Download Update 28 through Steam.");
            return output;
        }
        internal static string Prepare(string root) {
            var bin=Bin(root);var original=Path.Combine(bin,"Pavlov-Win64-Shipping.exe");
            LegacyLaunch.RequireHash(original,Original);
            LegacyLaunch.RequireHash(Path.Combine(bin,"steam_api64.dll"),"a178f19a516023efc3cc30b1e90fbeda838d08d4f1fa006b895608d67fa60eac");
            var target=Path.Combine(bin,CopyName);
            if(File.Exists(target)){LegacyLaunch.RequireHash(target,Prepared);return target;}
            var output=Route(File.ReadAllBytes(original));
            // CreateNew prevents replacement, including when another installer races us.
            using(var stream=new FileStream(target,FileMode.CreateNew,FileAccess.Write,FileShare.None))stream.Write(output,0,output.Length);
            LegacyLaunch.RequireHash(target,Prepared);return target;
        }
        internal static ProcessStartInfo LaunchPlan(string root) {
            var info=LegacyLaunch.StartInfo(Bin(root));info.FileName=Path.Combine(Bin(root),CopyName);return info;
        }
        internal static bool Running() {
            return Process.GetProcesses().Any(p=> {try{return p.ProcessName.StartsWith("Pavlov-Community-",StringComparison.OrdinalIgnoreCase)||p.ProcessName=="Pavlov-Win64-Shipping";}catch{return false;}});
        }
        internal static async Task CheckMaster() {
            using(var handler=new HttpClientHandler {UseProxy=false,AllowAutoRedirect=false})
            using(var client=new HttpClient(handler) {Timeout=TimeSpan.FromSeconds(5)})
            using(var response=await client.PostAsync(Master+"/servers/v1/list",new StringContent("{}",Encoding.UTF8,"application/json"))) {
                if(!response.IsSuccessStatusCode)throw new IOException("The community directory is unavailable. Start the local server tools and try again.");
                var payload=Program.Json.DeserializeObject(await response.Content.ReadAsStringAsync()) as Dictionary<string,object>;
                if(payload==null||!payload.ContainsKey("result")||Convert.ToString(payload["result"])!="Success"||!payload.ContainsKey("servers")||!(payload["servers"] is object[]))
                    throw new IOException("The community directory returned an unexpected response.");
            }
        }
    }

    static class CommunityTests {
        internal static void Run() {
            var original=Encoding.Unicode.GetBytes("head https://pavlov-ms.vankrupt.com middle https://pavlov-ms.vankrupt.com tail");
            var unchanged=(byte[])original.Clone();var changed=CommunityClient.Route(original);
            if(!original.SequenceEqual(unchanged)||changed.Length!=original.Length)throw new Exception("Routing must preserve the original bytes and copy size.");
            if(Encoding.Unicode.GetString(changed)!="head "+CommunityClient.Master.PadRight("https://pavlov-ms.vankrupt.com".Length,'/')+" middle "+CommunityClient.Master.PadRight("https://pavlov-ms.vankrupt.com".Length,'/')+" tail")throw new Exception("Routing must preserve the compiled URL length.");
            bool refused=false;try{CommunityClient.Route(Encoding.Unicode.GetBytes("unknown build"));}catch(IOException){refused=true;}
            if(!refused)throw new Exception("Unknown URL layouts must be rejected.");
            var plan=CommunityClient.LaunchPlan(Path.GetTempPath());
            if(!plan.FileName.EndsWith(CommunityClient.CopyName)||plan.Arguments!=""||plan.UseShellExecute||plan.EnvironmentVariables["SteamAppId"]!="555160")throw new Exception("Community launch must select the routed copy and real Steam context.");
        }
    }

    sealed class PlayerApp:Form {
        readonly Button launch=new Button(),install=new Button();
        readonly ComboBox builds=new ComboBox {DropDownStyle=ComboBoxStyle.DropDownList};
        bool IsUpdate28 {get{return builds.SelectedIndex==0;}}
        string BuildKey {get{return ((GameBuild)builds.SelectedItem).Key;}}
        string BuildName {get{return BuildKey=="update21"?"Update 21":IsUpdate28?"Update 28":"Update 22";}}
        readonly Dictionary<string,string> folders=new Dictionary<string,string>();
        string root {get{string value;return folders.TryGetValue(BuildKey,out value)?value:null;}set{folders[BuildKey]=value;}}
        void ManageBuilds(){if(busy)return;using(var manager=new BuildManager(builds.SelectedIndex)){manager.ShowDialog(this);foreach(var build in GameBuilds.Catalog())if(build.Folder!=null)folders[build.Key]=build.Folder;SaveSettings();}RefreshState();}
        readonly Label status=new Label(),hint=new Label();
        readonly ProgressBar progress=new ProgressBar();
        readonly Timer downloadTimer=new Timer {Interval=5000};
        readonly string settingsPath=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"PavlovCommons","CommunityPlayer","settings.json");
        bool busy,prepared,hasSavedSelection;string lastError="";
        internal PlayerApp() {
            Text="Pavlov Commons";ClientSize=new Size(540,455);MinimumSize=new Size(556,494);MaximumSize=new Size(556,494);
            Font=new Font("Segoe UI",10);BackColor=Color.FromArgb(246,247,249);StartPosition=FormStartPosition.CenterScreen;MaximizeBox=false;
            var title=new Label {Text="Pavlov Commons",Font=new Font("Segoe UI Semibold",25),Location=new Point(32,34),AutoSize=true};Controls.Add(title);
            Controls.Add(new Label {Text="Your community. Your servers.",ForeColor=Color.DimGray,Location=new Point(35,88),AutoSize=true});
            builds.SetBounds(33,116,475,30);builds.Items.AddRange(GameBuilds.Catalog());builds.SelectedIndex=0;Controls.Add(builds);
            var card=new Panel {Location=new Point(32,170),Size=new Size(476,164),BackColor=Color.White};Controls.Add(card);
            status.SetBounds(20,19,435,30);status.Font=new Font("Segoe UI Semibold",12);card.Controls.Add(status);
            hint.SetBounds(20,52,435,43);hint.ForeColor=Color.DimGray;card.Controls.Add(hint);
            launch.Text="Launch";launch.SetBounds(20,106,255,40);launch.FlatStyle=FlatStyle.Flat;launch.FlatAppearance.BorderSize=0;launch.BackColor=Color.FromArgb(177,37,45);launch.ForeColor=Color.White;card.Controls.Add(launch);
            install.Text="Install";install.SetBounds(289,106,166,40);install.FlatStyle=FlatStyle.Flat;install.FlatAppearance.BorderColor=Color.LightGray;card.Controls.Add(install);
            progress.SetBounds(32,344,476,4);progress.Style=ProgressBarStyle.Marquee;progress.Visible=false;Controls.Add(progress);
            var settings=new LinkLabel {Text="Settings & help",Location=new Point(33,371),AutoSize=true,LinkColor=Color.FromArgb(80,80,90)};Controls.Add(settings);
            var maps=new LinkLabel {Text="Maps",Location=new Point(455,371),AutoSize=true,LinkColor=Color.FromArgb(80,80,90)};Controls.Add(maps);maps.LinkClicked+=(s,e)=>{using(var browser=new WorkshopBrowser())browser.ShowDialog(this);};
            Controls.Add(new Label {Text="Local community playtest",Location=new Point(33,414),AutoSize=true,ForeColor=Color.Gray,Font=new Font("Segoe UI",9)});
            builds.SelectedIndexChanged+=(s,e)=>{downloadTimer.Stop();if(root==null)root=GameBuilds.Detect(BuildKey);SaveSettings();RefreshState();};
            launch.Click+=async(s,e)=>await Work(async()=>{
                
                if(CommunityClient.Running())throw new IOException("Pavlov is already running. Switch to the game to play.");
                if(!Process.GetProcessesByName("steam").Any())throw new IOException("Open Steam and sign into the account that owns Pavlov, then try Launch again.");
                if(!IsUpdate28){status.Text="Starting "+BuildName+"…";var plan=await Task.Run(()=>GameBuilds.LaunchOriginal(root,BuildKey));Process.Start("steam://rungameid/250820");Process.Start(plan);status.Text=BuildName+" launched";hint.Text="Open Play Online and enable Community Servers. Map compatibility is still being tested.";return;}
                status.Text="Connecting to your community…";await CommunityClient.CheckMaster();
                await Task.Run(()=>CommunityClient.Prepare(root));
                GameBuilds.ConfigureDirectory(false);
                Process.Start("steam://rungameid/250820");
                Process.Start(CommunityClient.LaunchPlan(root));status.Text="Game launched";hint.Text="Choose Play Online, then select Cooking.";
            });
            install.Click+=async(s,e)=>await Install();settings.LinkClicked+=(s,e)=>Settings();
            downloadTimer.Tick+=async(s,e)=> {if(!busy&&root==null&&CommunityClient.Detect()!=null){downloadTimer.Stop();await Install();}};
            LoadSettings();foreach(var build in GameBuilds.Catalog())if(build.Folder!=null)folders[build.Key]=build.Folder;if(!hasSavedSelection&&!folders.ContainsKey("update28")&&folders.ContainsKey("update22"))builds.SelectedIndex=1;if(root==null)root=GameBuilds.Detect(BuildKey);RefreshState();
        }
        void RefreshState() {
            prepared=IsUpdate28?GameBuilds.Matches(root,"update28")&&File.Exists(Path.Combine(CommunityClient.Bin(root),CommunityClient.CopyName)):GameBuilds.ReadyOriginal(root,BuildKey);
            launch.Text=IsUpdate28?"Launch":"Launch test";
            if(!IsUpdate28){status.Text=prepared?BuildName+" ready":root!=null?"Verify "+BuildName:"Install "+BuildName;hint.Text=prepared?"Enable Community Servers in Play Online. Map compatibility is still being tested.":root!=null?"Your download was found. Verify it before the launch test.":"Download this build or choose its folder in Settings.";launch.Enabled=prepared&&!busy;install.Enabled=!busy;install.Text=root==null?"Install":"Verify files";return;}
            status.Text=prepared?"Ready to play":root!=null?"Finish setting up":"Install Update 28";
            hint.Text=prepared?"Launch connects the game to your community directory.":root!=null?"Your download was found. Select Install to prepare it.":"You’ll need Pavlov on Steam and SteamVR.";
            launch.Enabled=prepared&&!busy;install.Enabled=!busy;install.Text=prepared?"Repair":"Install";
        }
        async Task Work(Func<Task> action) {
            if(busy)return;busy=true;launch.Enabled=install.Enabled=builds.Enabled=false;progress.Visible=true;
            try{await action();lastError="";}catch(Exception ex){lastError=ex.Message;status.Text="Something needs attention";hint.Text=lastError;}
            finally{busy=false;progress.Visible=false;launch.Enabled=prepared;install.Enabled=builds.Enabled=true;}
        }
        async Task Install() {
            if(!IsUpdate28){
                if(root==null)root=GameBuilds.Detect(BuildKey);
                if(root==null){ManageBuilds();return;}
                await Work(async()=>{status.Text="Verifying "+BuildName+"…";hint.Text="Checking all game files against Steam’s manifest.";await Task.Run(()=>GameBuilds.RegisterOriginal(root,BuildKey));SaveSettings();RefreshState();});return;
            }
            if(root==null)root=GameBuilds.Detect("update28");
            if(root==null){ManageBuilds();return;}
            await Work(async()=>{
                if(root==null)root=GameBuilds.Detect("update28");
                if(root==null){
                    Clipboard.SetText(CommunityClient.Download);Process.Start("steam://open/console");
                    status.Text="Download in Steam";hint.Text="Paste the copied command into Steam’s console. When the download finishes, select Install again.";
                    downloadTimer.Start();return;
                }
                status.Text="Preparing your game…";hint.Text="Checking Update 28 and setting up the community connection.";
                await Task.Run(()=>CommunityClient.Prepare(root));SaveSettings();RefreshState();
            });
        }
        void LoadSettings(){try{if(File.Exists(settingsPath)){var data=Program.Json.DeserializeObject(File.ReadAllText(settingsPath)) as Dictionary<string,object>;if(data==null)return;hasSavedSelection=data.ContainsKey("selectedBuild");if(data.ContainsKey("folders")){var saved=data["folders"] as Dictionary<string,object>;if(saved!=null)foreach(var key in GameBuilds.Defaults().Select(b=>b.Key))if(saved.ContainsKey(key))folders[key]=Convert.ToString(saved[key]);}else if(data.ContainsKey("gameFolder")){var path=Convert.ToString(data["gameFolder"]);if(GameBuilds.Matches(path,"update28"))folders["update28"]=path;else if(GameBuilds.Matches(path,"update22"))folders["update22"]=path;else if(GameBuilds.Matches(path,"update21"))folders["update21"]=path;}if(data.ContainsKey("selectedBuild")){var key=Convert.ToString(data["selectedBuild"]);var index=Array.FindIndex(GameBuilds.Defaults(),b=>b.Key==key);if(index>=0)builds.SelectedIndex=index;}}}catch{}}
        void SaveSettings(){Directory.CreateDirectory(Path.GetDirectoryName(settingsPath));File.WriteAllText(settingsPath,Program.Json.Serialize(new {folders=folders,selectedBuild=BuildKey,master=CommunityClient.Master}),Encoding.UTF8);}
        void Settings() {
            if(busy)return;
            using(var form=new Form {Text="Settings & help",ClientSize=new Size(488,396),Font=Font,StartPosition=FormStartPosition.CenterParent,FormBorderStyle=FormBorderStyle.FixedDialog,MaximizeBox=false,MinimizeBox=false}) {
                var text=new Label {Text="Each game build keeps its own folder.\n\nUpdate 28 connects to the local community directory. Updates 21 and 22 use separate local test directories. Enable Community Servers in Play Online. Full multiplayer compatibility is still being tested.\n\nSteam sign-in stays in Steam. Choose a folder for the selected build, or manage downloads.",Location=new Point(24,24),Size=new Size(440,166)};form.Controls.Add(text);
                var folder=new Button {Text="Choose game folder",Location=new Point(24,200),Size=new Size(210,36)};form.Controls.Add(folder);
                folder.Click+=(s,e)=>{using(var choose=new FolderBrowserDialog {Description="Choose the folder for "+BuildKey,SelectedPath=root??""})if(choose.ShowDialog()==DialogResult.OK){if(!GameBuilds.Matches(choose.SelectedPath,BuildKey)){MessageBox.Show(form,"This folder does not contain the selected game build.");return;}root=choose.SelectedPath;SaveSettings();RefreshState();form.Close();}};
                var directory=new Button {Text="Open server directory",Location=new Point(246,200),Size=new Size(217,36)};form.Controls.Add(directory);directory.Click+=(s,e)=>Process.Start("http://127.0.0.1:3000");
                var details=new LinkLabel {Text="Copy connection details",Location=new Point(24,256),AutoSize=true};form.Controls.Add(details);
                details.LinkClicked+=(s,e)=>{Clipboard.SetText("Pavlov Commons local community playtest\nMaster: "+CommunityClient.Master+"\nBuild: "+BuildKey+"\nManifest: "+GameBuilds.Definition(BuildKey).Manifest+"\n"+Program.Redact(lastError));details.Text="Copied";};
                var manage=new Button {Text="Manage game builds",Location=new Point(24,300),Size=new Size(210,32)};form.Controls.Add(manage);manage.Click+=(s,e)=>ManageBuilds();
                var close=new Button {Text="Done",DialogResult=DialogResult.OK,Location=new Point(353,350),Size=new Size(110,32)};form.Controls.Add(close);form.AcceptButton=close;form.CancelButton=close;form.ShowDialog(this);
            }
        }
    }
}

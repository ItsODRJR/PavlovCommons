using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Net.Http;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace PavlovCommons {
    public sealed class MapVersion {
        public string Label,ContentId,Source,DownloadFolder;
        public bool SteamLinked;
        public override string ToString(){return Label;}
    }
    public sealed class WorkshopMap {
        public string Id,Title,Availability="unchecked",SelectedContentId,SelectedVersionKey;
        public List<MapVersion> Versions=new List<MapVersion>();
        public override string ToString(){return Title;}
    }
    static class MapLibrary {
        internal static readonly string Root=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"PavlovCommons","WorkshopLibrary");
        internal static string Id(string input) {
            string value=input.Trim();Uri uri;
            if(Uri.TryCreate(value,UriKind.Absolute,out uri)) {
                if(uri.Scheme!="https"||uri.Host!="steamcommunity.com"||!uri.IsDefaultPort||uri.UserInfo!=""||!(uri.AbsolutePath=="/sharedfiles/filedetails/"||uri.AbsolutePath=="/workshop/filedetails/"))throw new ArgumentException("Paste a Steam Workshop map link or its item ID.");
                var matches=Regex.Matches(uri.Query,@"(?:\?|&)id=([0-9]+)(?=&|$)");if(matches.Count!=1)throw new ArgumentException("The link needs one item ID.");value=matches[0].Groups[1].Value;
            }
            ulong parsed;if(!Regex.IsMatch(value,@"^[1-9][0-9]{0,19}$")||!UInt64.TryParse(value,out parsed)||parsed==UInt64.MaxValue)throw new ArgumentException("Use a valid Steam item or content ID.");return value;
        }
        internal static string Page(string id){return "https://steamcommunity.com/sharedfiles/filedetails/?id="+Id(id);}
        internal static List<WorkshopMap> Load() {
            var path=Path.Combine(Root,"library.json");
            if(File.Exists(path)) {
                var maps=Program.Json.Deserialize<List<WorkshopMap>>(File.ReadAllText(path));
                if(maps==null||maps.Count>500)throw new IOException("Map library is invalid.");
                foreach(var map in maps){Id(map.Id);if(map.Versions==null)map.Versions=new List<MapVersion>();foreach(var version in map.Versions)if(version.ContentId!=null)Id(version.ContentId);ApplyHistory(map);}
                return maps;
            }
            var defaults=new List<WorkshopMap>{new WorkshopMap {Id="1773275497",Title="ttt_town",Versions=new List<MapVersion>{new MapVersion {Label="Sep 4, 2019 · 9:25pm — content ID needed",Source="User requested this change-note entry; no downloadable content ID verified."}}},new WorkshopMap {Id="2004059036",Title="Cooking"}};foreach(var map in defaults)ApplyHistory(map);return defaults;
        }
        internal static void ApplyHistory(WorkshopMap map) {
            var path=Path.Combine(Root,"history",Id(map.Id)+".json");if(!File.Exists(path))return;
            try{if(new FileInfo(path).Length>2000000)return;var candidate=Program.Json.Deserialize<WorkshopMap>(Program.Json.Serialize(map));MergeHistory(candidate,File.ReadAllText(path));map.Versions=candidate.Versions;map.SelectedVersionKey=candidate.SelectedVersionKey;}catch{ /* A failed cache must not prevent live fetching or remove saved choices. */ }
        }
        internal static void MergeHistory(WorkshopMap map,string json) {
            var history=(Dictionary<string,object>)Program.Json.DeserializeObject(json);
            if(Convert.ToString(history["itemId"])!=map.Id||Convert.ToString(history["historyResult"])!="OK")throw new IOException("Workshop history does not match this item.");
            foreach(var change in ((object[])history["changes"]).Cast<Dictionary<string,object>>().OrderBy(c=>Convert.ToInt64(c["timestamp"]))) {
                var content=Convert.ToString(change["manifestId"]);if(String.IsNullOrEmpty(content)||content=="0"||content==UInt64.MaxValue.ToString(CultureInfo.InvariantCulture))continue;Id(content);
                var timestamp=Convert.ToInt64(change["timestamp"]);var version=map.Versions.Find(v=>v.ContentId==content);
                // Resolve the previously recorded explicit player request without
                // losing its position or substituting the current upload.
                if(version==null&&map.Id=="1773275497"&&timestamp==1567650343)version=map.Versions.Find(v=>v.ContentId==null&&v.Label.StartsWith("Sep 4, 2019",StringComparison.Ordinal));
                if(version==null){version=new MapVersion();map.Versions.Add(version);}else if(version.ContentId!=null)continue;
                var oldKey=version.Label;version.Label=new DateTime(1970,1,1,0,0,0,DateTimeKind.Utc).AddSeconds(timestamp).ToLocalTime().ToString("yyyy-MM-dd HH:mm",CultureInfo.InvariantCulture)+" · Steam history";
                version.ContentId=content;version.SteamLinked=true;version.Source="Steam client PublishedFile.GetChangeHistory; timestamp "+timestamp;
                if(oldKey!=null&&map.SelectedVersionKey==oldKey)map.SelectedVersionKey=content;
            }
        }
        internal static void Save(List<WorkshopMap> maps){Directory.CreateDirectory(Root);var path=Path.Combine(Root,"library.json");var pending=path+".pending";File.WriteAllText(pending,Program.Json.Serialize(maps),Encoding.UTF8);if(File.Exists(path))File.Replace(pending,path,null);else File.Move(pending,path);}
        internal static async Task Refresh(WorkshopMap map) {
            using(var handler=new HttpClientHandler {AllowAutoRedirect=false})
            using(var client=new HttpClient(handler) {Timeout=TimeSpan.FromSeconds(12)})
            using(var reply=await client.PostAsync("https://api.steampowered.com/ISteamRemoteStorage/GetPublishedFileDetails/v1/",new FormUrlEncodedContent(new Dictionary<string,string>{{"itemcount","1"},{"publishedfileids[0]",Id(map.Id)}}))) {
                reply.EnsureSuccessStatusCode();var text=await reply.Content.ReadAsStringAsync();if(text.Length>1000000)throw new IOException("Steam returned too much metadata.");
                var envelope=(Dictionary<string,object>)Program.Json.DeserializeObject(text);var body=(Dictionary<string,object>)envelope["response"];var records=(object[])body["publishedfiledetails"];var details=(Dictionary<string,object>)records[0];
                map.Availability="unknown";
                int result=Convert.ToInt32(details["result"]);
                if(result!=1){map.Availability=result==9?"missing or private":result==15?"access denied":"unavailable";return;}
                if(Convert.ToString(details["publishedfileid"])!=map.Id||Convert.ToString(details["consumer_app_id"])!="555160"){map.Availability="wrong game";return;}
                if(details.ContainsKey("banned")&&Convert.ToBoolean(details["banned"])){map.Availability="unavailable";return;}
                if(details.ContainsKey("visibility")&&Convert.ToInt32(details["visibility"])==2){map.Availability="private";return;}
                map.Title=Convert.ToString(details["title"]);map.Availability="metadata available";
                if(details.ContainsKey("hcontent_file")) {
                    var content=Convert.ToString(details["hcontent_file"],CultureInfo.InvariantCulture);if(content=="0")return;Id(content);
                    if(!map.Versions.Any(v=>v.ContentId==content)) {
                        string date=details.ContainsKey("time_updated")?new DateTime(1970,1,1,0,0,0,DateTimeKind.Utc).AddSeconds(Convert.ToInt64(details["time_updated"])).ToString("yyyy-MM-dd",CultureInfo.InvariantCulture):"date unknown";
                        map.Versions.Add(new MapVersion {Label=date+" · Steam upload (not playtested)",ContentId=content,SteamLinked=true,Source="Steam GetPublishedFileDetails observed "+DateTime.UtcNow.ToString("o")});
                    }
                }
                ApplyHistory(map);
            }
        }
        internal static string Quote(string value){if(value.IndexOfAny(new[]{'"','\r','\n','\0'})>=0)throw new ArgumentException("Invalid path.");return "\""+value.TrimEnd('\\')+"\"";}
        internal static ProcessStartInfo Plan(string tool,WorkshopMap map,MapVersion version,string destination) {
            Id(map.Id);if(version==null||version.ContentId==null)throw new InvalidOperationException("This date has no known downloadable content ID. It cannot be downloaded yet.");Id(version.ContentId);
            // A known raw content ID is -ugc, not a PublishedFileId or game depot.
            return new ProcessStartInfo(Path.GetFullPath(tool),"-app 555160 -ugc "+version.ContentId+" -qr -dir "+Quote(Path.GetFullPath(destination))) {UseShellExecute=false,WorkingDirectory=Path.GetFullPath(destination)};
        }
        internal static object[] Inventory(string destination) {
            return Files(new DirectoryInfo(destination)).Select(f=>(object)new {path=f.FullName.Substring(destination.TrimEnd(Path.DirectorySeparatorChar).Length+1),bytes=f.Length,sha256=LegacyLaunch.Fingerprint(f.FullName)}).ToArray();
        }
        static IEnumerable<FileInfo> Files(DirectoryInfo folder) {
            if((folder.Attributes&FileAttributes.ReparsePoint)!=0)throw new IOException("Download folders must not be links.");
            foreach(var file in folder.GetFiles("*.pak")){if((file.Attributes&FileAttributes.ReparsePoint)!=0)throw new IOException("Downloaded files must not be links.");yield return file;}
            foreach(var child in folder.GetDirectories()){if(child.Name.StartsWith("."))continue;foreach(var file in Files(child))yield return file;}
        }
    }
    sealed class WorkshopBrowser:Form {
        readonly List<WorkshopMap> maps;readonly ListBox list=new ListBox();readonly ComboBox versions=new ComboBox();readonly TextBox search=new TextBox();
        readonly Label title=new Label(),info=new Label(),notice=new Label();readonly Button download=new Button();bool busy;string tool;
        readonly Button find=new Button(),previous=new Button(),next=new Button(),saved=new Button();readonly Label searchStatus=new Label(),searchLabel=new Label();
        List<WorkshopMap> results=new List<WorkshopMap>();bool savedMode;int resultPage=1,totalPages=1;string currentQuery="";
        WorkshopMap Selected {get{return list.SelectedItem as WorkshopMap;}}
        MapVersion Version {get{return versions.SelectedItem as MapVersion;}}
        internal WorkshopBrowser() {
            Text="Maps · Pavlov Commons";ClientSize=new Size(820,560);MinimumSize=new Size(836,599);Font=new Font("Segoe UI",10);StartPosition=FormStartPosition.CenterParent;BackColor=Color.FromArgb(246,247,249);
            maps=MapLibrary.Load();Controls.Add(new Label {Text="Workshop maps",Font=new Font("Segoe UI Semibold",21),Location=new Point(25,20),AutoSize=true});
            search.SetBounds(25,78,185,28);Controls.Add(search);search.MaxLength=120;search.TextChanged+=(s,e)=>{if(savedMode)Filter();};search.KeyDown+=async(s,e)=>{if(e.KeyCode==Keys.Enter){e.SuppressKeyPress=true;await SearchWorkshop(1);}};
            find.Text="Search";find.SetBounds(215,76,75,30);Controls.Add(find);find.Click+=async(s,e)=>await SearchWorkshop(1);
            list.SetBounds(25,120,265,305);list.BorderStyle=BorderStyle.None;list.DisplayMember="Title";Controls.Add(list);list.SelectedIndexChanged+=async(s,e)=>{ShowMap();if(!busy&&Selected!=null)await RefreshMetadata();};
            previous.Text="‹";previous.SetBounds(25,436,48,30);Controls.Add(previous);previous.Click+=async(s,e)=>await SearchWorkshop(resultPage-1);
            next.Text="›";next.SetBounds(242,436,48,30);Controls.Add(next);next.Click+=async(s,e)=>await SearchWorkshop(resultPage+1);
            searchStatus.SetBounds(80,442,158,40);searchStatus.TextAlign=ContentAlignment.TopCenter;searchStatus.ForeColor=Color.DimGray;Controls.Add(searchStatus);
            saved.Text="Saved maps";saved.SetBounds(650,28,130,34);Controls.Add(saved);saved.Click+=async(s,e)=>{if(busy)return;if(savedMode){await SearchWorkshop(1);}else{savedMode=true;saved.Text="Workshop";searchLabel.Text="Filter saved maps";Filter();}};
            title.SetBounds(320,79,465,45);title.Font=new Font("Segoe UI Semibold",17);Controls.Add(title);
            info.SetBounds(320,135,460,46);info.ForeColor=Color.DimGray;Controls.Add(info);
            Controls.Add(new Label {Text="Version",Location=new Point(320,193),AutoSize=true});versions.SetBounds(320,220,460,30);versions.DropDownStyle=ComboBoxStyle.DropDownList;Controls.Add(versions);versions.SelectedIndexChanged+=(s,e)=>ShowVersion();
            notice.SetBounds(320,270,460,91);notice.ForeColor=Color.DimGray;Controls.Add(notice);
            download.Text="Download version";download.SetBounds(320,376,220,40);Controls.Add(download);download.Click+=async(s,e)=>await Download();
            Add("Refresh versions",550,376,230,async()=>await RefreshMetadata(true));
            Add("Open in Steam",320,430,145,()=>{if(Selected!=null)Process.Start(MapLibrary.Page(Selected.Id));});
            Add("Change notes",475,430,145,()=>{if(Selected!=null)Process.Start("https://steamcommunity.com/sharedfiles/filedetails/changelog/"+Selected.Id);});
            Add("Add version",630,430,150,AddVersion);
            Add("Add by ID",25,490,125,AddMap);Add("Open in Steam",160,490,130,()=>Process.Start(WorkshopSearch.Url(search.Text,savedMode?1:resultPage)));
            Add("Download tool…",320,490,150,ChooseTool);Add("Open downloads",480,490,150,()=>{Directory.CreateDirectory(MapLibrary.Root);Process.Start(MapLibrary.Root);});
            Add("Save map",640,490,140,()=>{if(Selected==null)return;if(maps.All(m=>m.Id!=Selected.Id)){if(maps.Count>=500)throw new IOException("Your saved library is full.");maps.Add(Selected);}MapLibrary.Save(maps);notice.Text="Saved to your map library, including its version choices.";});
            searchLabel.Text="Search Steam Workshop";searchLabel.Location=new Point(25,55);searchLabel.AutoSize=true;searchLabel.ForeColor=Color.Gray;Controls.Add(searchLabel);Filter();
            FormClosing+=(s,e)=>{if(busy){e.Cancel=true;notice.Text="Wait for the current search or download to finish.";}};
            var toolSetting=Path.Combine(MapLibrary.Root,"tool.txt");if(File.Exists(toolSetting))tool=File.ReadAllText(toolSetting);
            Shown+=async(s,e)=>await SearchWorkshop(1);
        }
        void Add(string text,int x,int y,int width,Action action){var button=new Button {Text=text,Location=new Point(x,y),Size=new Size(width,34)};button.Click+=(s,e)=>{if(busy)return;try{action();}catch(Exception ex){notice.Text=ex.Message;}};Controls.Add(button);}
        void Filter(){var selected=Selected;list.Items.Clear();var visible=savedMode?maps.Where(m=>(m.Title+" "+m.Id).IndexOf(search.Text,StringComparison.OrdinalIgnoreCase)>=0):results;foreach(var map in visible)list.Items.Add(map);if(selected!=null&&list.Items.Contains(selected))list.SelectedItem=selected;else if(list.Items.Count>0)list.SelectedIndex=0;else{title.Text="No maps found";info.Text="";notice.Text="Try another search or add a Workshop item by ID.";versions.Items.Clear();download.Enabled=false;}previous.Enabled=!savedMode&&!busy&&resultPage>1;next.Enabled=!savedMode&&!busy&&resultPage<totalPages;if(savedMode)searchStatus.Text=list.Items.Count+" saved maps";}
        async Task SearchWorkshop(int page){if(busy||page<1)return;busy=true;bool succeeded=false;download.Enabled=find.Enabled=previous.Enabled=next.Enabled=saved.Enabled=false;list.Enabled=false;searchStatus.Text="Searching Steam…";
            try{var query=page==1?search.Text:currentQuery;var response=await WorkshopSearch.Find(query,page);results=response.Maps.Select(m=>maps.Find(known=>known.Id==m.Id)??m).ToList();savedMode=false;search.Text=query;saved.Text="Saved maps";searchLabel.Text="Search Steam Workshop";resultPage=page;totalPages=response.TotalPages;currentQuery=query;Filter();searchStatus.Text="Page "+resultPage+" / "+Math.Max(1,totalPages)+(response.TotalCount>=0?"\n"+response.TotalCount+" results":"");succeeded=true;}
            catch(Exception ex){searchStatus.Text="Search unavailable";notice.Text=ex is OperationCanceledException?"Steam search timed out. Try again or open the search in Steam.":"Steam search failed: "+ex.Message;}
            finally{busy=false;find.Enabled=saved.Enabled=list.Enabled=true;previous.Enabled=!savedMode&&resultPage>1;next.Enabled=!savedMode&&resultPage<totalPages;if(succeeded)ShowVersion();}
            if(succeeded&&Selected!=null)await RefreshMetadata();
        }
        void ShowMap(){versions.Items.Clear();if(Selected==null)return;title.Text=Selected.Title;info.Text="Workshop "+Selected.Id+" · "+Selected.Availability+"\nUpdate 28 compatibility: not verified";foreach(var version in Selected.Versions)versions.Items.Add(version);if(versions.Items.Count>0){var saved=Selected.Versions.Find(v=>(v.ContentId??v.Label)==Selected.SelectedVersionKey);versions.SelectedItem=saved??Selected.Versions[0];}else{notice.Text="Refresh from Steam to find the current upload.";download.Enabled=false;}}
        void ShowVersion(){download.Enabled=!busy&&Version!=null&&Version.ContentId!=null&&Selected!=null&&Selected.Availability=="metadata available";notice.Text=Version==null?"Choose a version.":Version.ContentId==null?"This dated update is recorded, but its content ID is unknown. Download is unavailable until that ID is found.":(Version.SteamLinked?"Steam links this content ID to this map.":"Manually supplied content ID. Its association with this map has not been verified.")+"\n"+(Version.DownloadFolder==null?"Not downloaded by this app. Downloading does not install it on your server.":"Downloaded locally; server load and client compatibility remain untested.");if(Selected!=null&&Version!=null){Selected.SelectedVersionKey=Version.ContentId??Version.Label;try{MapLibrary.Save(maps);}catch(Exception ex){notice.Text="Could not save your version choice: "+ex.Message;}}}
        async Task RefreshMetadata(bool forceHistory=false){if(busy||Selected==null)return;var map=Selected;busy=true;download.Enabled=false;list.Enabled=false;notice.Text="Checking Steam…";string error=null;
            try{await MapLibrary.Refresh(map);if(map.Availability=="metadata available"){notice.Text="Fetching available versions from Steam…";try{await WorkshopHistoryClient.Fetch(map,forceHistory);}catch(Exception ex){error=ex.Message;}}MapLibrary.Save(maps);Filter();}
            catch(Exception ex){map.Availability="unknown";error="Steam check failed: "+ex.Message;}
            finally{busy=false;list.Enabled=true;previous.Enabled=!savedMode&&resultPage>1;next.Enabled=!savedMode&&resultPage<totalPages;ShowVersion();if(error!=null)notice.Text=error;}}
        static string Prompt(string caption,string description){using(var dialog=new Form {Text=caption,ClientSize=new Size(460,150),StartPosition=FormStartPosition.CenterParent,FormBorderStyle=FormBorderStyle.FixedDialog,MaximizeBox=false,MinimizeBox=false}){dialog.Controls.Add(new Label {Text=description,Location=new Point(16,15),Size=new Size(425,38)});var input=new TextBox {Location=new Point(16,58),Width=425};dialog.Controls.Add(input);var ok=new Button {Text="Add",DialogResult=DialogResult.OK,Location=new Point(341,103),Width=100};dialog.Controls.Add(ok);dialog.AcceptButton=ok;return dialog.ShowDialog()==DialogResult.OK?input.Text:null;}}
        async void AddMap(){var value=Prompt("Add Workshop map","Paste a Steam Workshop link or item ID");if(value==null)return;try{var id=MapLibrary.Id(value);var map=maps.Find(m=>m.Id==id);if(map==null){map=new WorkshopMap {Id=id,Title="Workshop "+id};maps.Add(map);}savedMode=true;saved.Text="Workshop";searchLabel.Text="Filter saved maps";search.Text="";Filter();list.SelectedItem=map;MapLibrary.Save(maps);await RefreshMetadata();}catch(Exception ex){notice.Text=ex.Message;}}
        void AddVersion(){if(Selected==null)return;var content=Prompt("Add known version","Steam content / manifest ID (not the Workshop item ID)");if(content==null)return;content=MapLibrary.Id(content);if(content==Selected.Id)throw new ArgumentException("The item ID is not a version ID.");var label=Prompt("Version name","A date or name for this version");if(String.IsNullOrWhiteSpace(label))return;var existing=Selected.Versions.Find(v=>v.ContentId==content);if(existing==null)Selected.Versions.Add(existing=new MapVersion {Label=label.Substring(0,Math.Min(100,label.Length))+" · unverified",ContentId=content,Source="User supplied",SteamLinked=false});MapLibrary.Save(maps);ShowMap();versions.SelectedItem=existing;}
        void ChooseTool(){using(var dialog=new OpenFileDialog {Title="Choose DepotDownloader.exe from SteamRE’s release",Filter="DepotDownloader|DepotDownloader.exe",CheckFileExists=true})if(dialog.ShowDialog()==DialogResult.OK){tool=dialog.FileName;Directory.CreateDirectory(MapLibrary.Root);File.WriteAllText(Path.Combine(MapLibrary.Root,"tool.txt"),tool);notice.Text="Download tool selected. Steam sign-in happens in its own window.";}}
        async Task Download(){if(busy||Selected==null||Version==null||Version.ContentId==null)return;var map=Selected;var version=Version;if(tool==null||!File.Exists(tool)){ChooseTool();if(tool==null||!File.Exists(tool))return;}
            busy=true;download.Enabled=false;list.Enabled=versions.Enabled=search.Enabled=false;
            var destination=Path.Combine(MapLibrary.Root,"downloads",map.Id,version.ContentId,DateTime.UtcNow.ToString("yyyyMMddTHHmmss")+"-"+Guid.NewGuid().ToString("N").Substring(0,8));
            try{Directory.CreateDirectory(destination);var plan=MapLibrary.Plan(tool,map,version,destination);notice.Text="Finish Steam sign-in in the download window. This app never reads your password or Steam Guard code.";
                using(var process=Process.Start(plan)){await Task.Run(()=>process.WaitForExit());var code=process.ExitCode;if(code!=0)throw new IOException("Download did not finish (exit "+code+"). Steam may no longer serve this version. See the tool’s window for its error.");}
                var files=await Task.Run(()=>MapLibrary.Inventory(destination));if(files.Length==0)throw new IOException("No map package was downloaded. This version is not ready.");
                File.WriteAllText(Path.Combine(destination,"download-receipt.json"),Program.Json.Serialize(new {itemId=map.Id,requestedContentId=version.ContentId,source=version.Source,steamLinked=version.SteamLinked,downloadedUtc=DateTime.UtcNow.ToString("o"),toolSha256=LegacyLaunch.Fingerprint(tool),files=files,serverInstalled=false,liveLoaded=false}),Encoding.UTF8);
                version.DownloadFolder=destination;map.SelectedContentId=version.ContentId;MapLibrary.Save(maps);
            }catch(Exception ex){notice.Text=ex.Message;return;}finally{busy=false;list.Enabled=versions.Enabled=search.Enabled=true;download.Enabled=Version!=null&&Version.ContentId!=null&&Selected.Availability=="metadata available";}
            ShowVersion();
        }
    }
    static class WorkshopTests {
        internal static void Run(){
            if(MapLibrary.Id("https://steamcommunity.com/sharedfiles/filedetails/?id=1773275497")!="1773275497"||MapLibrary.Id("8991865144719378905")!="8991865144719378905")throw new Exception("Workshop IDs must preserve precision.");
            foreach(var bad in new[]{"0","-1","18446744073709551616","https://steamcommunity.com.evil.example/sharedfiles/filedetails/?id=123","123\r\n-x","https://steamcommunity.com/sharedfiles/filedetails/?id=1&id=2"}){bool refused=false;try{MapLibrary.Id(bad);}catch(ArgumentException){refused=true;}if(!refused)throw new Exception("Unsafe Workshop identity accepted.");}
            var map=new WorkshopMap {Id="1773275497"};bool blocked=false;try{MapLibrary.Plan("tool.exe",map,new MapVersion {Label="September 2019"},Path.GetTempPath());}catch(InvalidOperationException){blocked=true;}if(!blocked)throw new Exception("Missing historical IDs must never fall back to latest.");
            var plan=MapLibrary.Plan("tool.exe",map,new MapVersion {ContentId="8991865144719378905"},Path.Combine(Path.GetTempPath(),"map downloads"));
            if(!plan.Arguments.Contains("-ugc 8991865144719378905 -qr")||plan.Arguments.Contains("-pubfile")||plan.Arguments.Contains("-password")||plan.Arguments.Contains("-remember-password")||plan.UseShellExecute)throw new Exception("Version downloads must use raw content IDs and interactive auth without a shell.");
            var oldLabel="Sep 4, 2019 · 9:25pm — content ID needed";
            var requested=new WorkshopMap {Id="1773275497",SelectedVersionKey=oldLabel,Versions=new List<MapVersion>{new MapVersion {Label=oldLabel}}};
            var history=Program.Json.Serialize(new {itemId="1773275497",historyResult="OK",changes=new[]{new {timestamp=1590063900L,manifestId="5120556982375226963"},new {timestamp=1567650343L,manifestId="5120556982375226963"},new {timestamp=1560807102L,manifestId="18446744073709551615"}}});
            MapLibrary.MergeHistory(requested,history);MapLibrary.MergeHistory(requested,history);
            if(requested.Versions.Count!=1||requested.Versions[0].ContentId!="5120556982375226963"||requested.SelectedVersionKey!="5120556982375226963"||!requested.Versions[0].SteamLinked)throw new Exception("Recovered history must resolve the requested version, retain selection, deduplicate reverts, and ignore invalid IDs.");
            bool wrongItem=false;try{MapLibrary.MergeHistory(new WorkshopMap {Id="123"},history);}catch(IOException){wrongItem=true;}if(!wrongItem)throw new Exception("History must not attach to another map.");
        }
    }
}

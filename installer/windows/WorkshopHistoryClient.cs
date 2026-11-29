using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Threading.Tasks;

namespace PavlovCommons {
    static class WorkshopHistoryClient {
        internal static string Helper {get{return Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"WorkshopHistory","PavlovWorkshopHistory.exe");}}
        internal static Dictionary<string,object> Validate(string json,string item) {
            if(json.Length>2000000)throw new IOException("Workshop history is too large.");
            var data=Program.Json.DeserializeObject(json) as Dictionary<string,object>;
            if(data==null||!data.ContainsKey("itemId")||Convert.ToString(data["itemId"])!=MapLibrary.Id(item)||!data.ContainsKey("historyResult")||Convert.ToString(data["historyResult"])!="OK"||!data.ContainsKey("changes")||!(data["changes"] is object[]))throw new IOException("Steam did not return history for this map.");
            var changes=(object[])data["changes"];
            if(changes.Length>2000||!data.ContainsKey("total")||Convert.ToInt64(data["total"])!=changes.Length||!data.ContainsKey("complete")||!Equals(data["complete"],true))throw new IOException("Steam returned incomplete version history. Try Refresh again.");
            return data;
        }
        internal static bool Fresh(string path,string item) {
            try{if(!File.Exists(path)||new FileInfo(path).Length>2000000)return false;var data=Validate(File.ReadAllText(path),item);var time=DateTime.Parse(Convert.ToString(data["timeUtc"]),System.Globalization.CultureInfo.InvariantCulture,System.Globalization.DateTimeStyles.RoundtripKind).ToUniversalTime();var age=DateTime.UtcNow-time;return age>=TimeSpan.Zero&&age<TimeSpan.FromHours(6);}catch{return false;}
        }
        internal static void Commit(WorkshopMap map,string pending,string cache) {
            var text=File.ReadAllText(pending);Validate(text,map.Id);
            var candidate=Program.Json.Deserialize<WorkshopMap>(Program.Json.Serialize(map));MapLibrary.MergeHistory(candidate,text);
            if(File.Exists(cache))File.Replace(pending,cache,null);else File.Move(pending,cache);
            map.Versions=candidate.Versions;map.SelectedVersionKey=candidate.SelectedVersionKey;
        }
        internal static async Task Fetch(WorkshopMap map,bool force,string cacheRoot=null) {
            var root=Path.GetFullPath(cacheRoot??Path.Combine(MapLibrary.Root,"history"));Directory.CreateDirectory(root);var cache=Path.Combine(root,MapLibrary.Id(map.Id)+".json");
            if(!force&&Fresh(cache,map.Id)){MapLibrary.MergeHistory(map,File.ReadAllText(cache));return;}
            if(!File.Exists(Helper))throw new IOException("The version fetcher is missing. Extract the complete launcher ZIP, including WorkshopHistory, and try again.");
            var pending=Path.Combine(root,map.Id+"-"+Guid.NewGuid().ToString("N")+".pending");
            try {
                var plan=new ProcessStartInfo(Helper,map.Id+" "+MapLibrary.Quote(pending)){UseShellExecute=false,CreateNoWindow=true,WorkingDirectory=AppDomain.CurrentDomain.BaseDirectory,RedirectStandardOutput=true,RedirectStandardError=true};
                using(var process=Process.Start(plan)) {
                    var output=process.StandardOutput.ReadToEndAsync();var errors=process.StandardError.ReadToEndAsync();
                    var finished=await Task.Run(()=>process.WaitForExit(75000));
                    if(!finished){try{process.Kill();process.WaitForExit();}catch{}throw new IOException("Steam's version lookup timed out. Your saved versions are still available.");}
                    await output;await errors;
                    if(process.ExitCode!=0)throw new IOException("Steam could not return the map's older versions. Your saved versions are still available; try Refresh again.");
                }
                if(!File.Exists(pending)||new FileInfo(pending).Length>2000000)throw new IOException("Steam's version response is missing or too large.");
                Commit(map,pending,cache);
            } finally {if(File.Exists(pending))File.Delete(pending);}
        }
        internal static void Test() {
            var root=Path.Combine(Path.GetTempPath(),"pavlov-history-test-"+Guid.NewGuid().ToString("N"));Directory.CreateDirectory(root);
            var map=new WorkshopMap {Id="1773275497",SelectedVersionKey="kept",Versions=new List<MapVersion>{new MapVersion {ContentId="123",Label="kept",DownloadFolder="preserve-this"}}};
            var cache=Path.Combine(root,"1773275497.json");var pending=Path.Combine(root,"pending.json");File.WriteAllText(cache,"previous-good-cache");
            var failed=Program.Json.Serialize(new {itemId="1773275497",historyResult="OK",total=2,complete=false,changes=new[]{new {timestamp=1567650343,manifestId="5120556982375226963"}}});File.WriteAllText(pending,failed);
            bool rejected=false;try{Commit(map,pending,cache);}catch(IOException){rejected=true;}
            if(!rejected||File.ReadAllText(cache)!="previous-good-cache"||map.Versions.Count!=1||map.Versions[0].DownloadFolder!="preserve-this")throw new Exception("Failed history must preserve the cache, saved versions and receipts.");
            var good=Program.Json.Serialize(new {itemId="1773275497",historyResult="OK",total=1,complete=true,timeUtc=DateTime.UtcNow.ToString("o"),changes=new[]{new {timestamp=1567650343,manifestId="5120556982375226963"}}});File.WriteAllText(pending,good);Commit(map,pending,cache);
            if(!Fresh(cache,map.Id)||map.Versions.Count!=2||map.Versions[0].DownloadFolder!="preserve-this"||map.SelectedVersionKey!="kept")throw new Exception("Successful history must merge without losing the current selection or receipts.");
            bool wrongItem=false;try{Validate(good,"123");}catch(IOException){wrongItem=true;}if(!wrongItem)throw new Exception("Fetched history must match the requested map.");
        }
    }
}

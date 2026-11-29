// See https://aka.ms/new-console-template for more information
using SteamKit2;
using SteamKit2.Internal;
using System.Text.Json;

// Read-only public metadata probe. No user credential, cookie, or token.
if(args.Length!=2||!ulong.TryParse(args[0],out var item)||item==0||item==ulong.MaxValue){Console.Error.WriteLine("Usage: WorkshopHistory ITEM_ID OUTPUT_JSON");return 2;}
var output=Path.GetFullPath(args[1]);
var report=new Dictionary<string,object?> { ["itemId"]=item.ToString(),["timeUtc"]=DateTime.UtcNow.ToString("o"),["authentication"]="anonymous" };
using var deadline=new CancellationTokenSource(TimeSpan.FromSeconds(65));
var steam=new SteamClient();var manager=new CallbackManager(steam);
var user=steam.GetHandler<SteamUser>()!;var unified=steam.GetHandler<SteamUnifiedMessages>()!;
var service=unified.CreateService<PublishedFile>();var loggedOn=new TaskCompletionSource<EResult>(TaskCreationOptions.RunContinuationsAsynchronously);
manager.Subscribe<SteamClient.ConnectedCallback>(_=>user.LogOnAnonymous());
manager.Subscribe<SteamUser.LoggedOnCallback>(c=>loggedOn.TrySetResult(c.Result));
using var stop=new CancellationTokenSource();var pump=Task.Run(()=>{while(!stop.IsCancellationRequested)manager.RunWaitCallbacks(TimeSpan.FromMilliseconds(100));});
try {
    Console.WriteLine("Connecting anonymously to Steam for public Workshop history...");steam.Connect();
    var login=await loggedOn.Task.WaitAsync(TimeSpan.FromSeconds(25),deadline.Token);report["loginResult"]=login.ToString();
    if(login==EResult.OK) {
        var entries=new List<object>();uint offset=0,total=0;bool complete=false;
        do {
            var request=new CPublishedFile_GetChangeHistory_Request {publishedfileid=item,startindex=offset,count=100,language=0};
            var history=await service.GetChangeHistory(request).ToTask().WaitAsync(TimeSpan.FromSeconds(15),deadline.Token);
            report["historyResult"]=history.Result.ToString();total=history.Body.total;report["total"]=total;
            if(history.Result!=EResult.OK)break;
            if(total>2000)throw new InvalidOperationException("This item's history exceeds the 2,000-entry limit.");
            entries.AddRange(history.Body.changes.Select(change=>(object)new {
                timestamp=change.timestamp,manifestId=Convert.ToString(Property(change,"manifest_id")),
                savedSnapshot=Property(change,"saved_snapshot")}));
            offset+=(uint)history.Body.changes.Count;
            if(offset>=total){complete=true;break;}
            if(history.Body.changes.Count==0)break;
        } while(offset<2000);
        report["changes"]=entries;report["complete"]=complete;
    }
} catch(Exception error) {report["error"]=error.GetType().Name+": "+error.Message;}
finally {steam.Disconnect();stop.Cancel();await pump;}
var json=JsonSerializer.Serialize(report,new JsonSerializerOptions {WriteIndented=true});
File.WriteAllText(output,json);Console.WriteLine("History report written; no account credentials used or stored.");
return report.TryGetValue("historyResult",out var result)&&Convert.ToString(result)=="OK"&&report.TryGetValue("complete",out var completeResult)&&Equals(completeResult,true)?0:1;
static object? Property(object source,string name)=>source.GetType().GetProperty(name)?.GetValue(source);

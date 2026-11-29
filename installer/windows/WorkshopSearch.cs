using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;

namespace PavlovCommons {
    sealed class WorkshopSearchPage {
        public List<WorkshopMap> Maps=new List<WorkshopMap>();
        public int Page,TotalPages,TotalCount;
    }
    static class WorkshopSearch {
        // User-driven public browse pages, not a background crawler. Titles and
        // item IDs are the only page data kept; no page scripts are executed.
        internal static string Url(string query,int page) {
            if(query==null||query.Length>120||page<1||page>10000)throw new ArgumentException("Use a search under 121 characters and a valid page.");
            return "https://steamcommunity.com/workshop/browse/?appid=555160&searchtext="+Uri.EscapeDataString(query)+"&browsesort="+(String.IsNullOrWhiteSpace(query)?"trend":"textsearch")+"&section=readytouseitems&actualsort="+(String.IsNullOrWhiteSpace(query)?"trend":"textsearch")+"&p="+page.ToString(CultureInfo.InvariantCulture)+"&numperpage=30&l=english";
        }
        internal static WorkshopSearchPage Parse(string html,int page) {
            if(html.Length>4000000)throw new IOException("Steam’s search page is too large.");
            var result=new WorkshopSearchPage {Page=page};var seen=new HashSet<string>();
            foreach(Match link in Regex.Matches(html,@"<a\b[^>]*\bhref\s*=\s*[""']https://steamcommunity\.com/sharedfiles/filedetails/\?id=(?<id>[0-9]+)(?:&[^""']*)?[""'][^>]*>(?<body>.*?)</a\s*>",RegexOptions.IgnoreCase|RegexOptions.Singleline,TimeSpan.FromSeconds(2))) {
                var id=MapLibrary.Id(link.Groups["id"].Value);if(!seen.Add(id))continue;
                var body=link.Groups["body"].Value;var alt=Regex.Match(body,@"\balt\s*=\s*[""'](?<title>[^""']*)[""']",RegexOptions.IgnoreCase);
                string title=WebUtility.HtmlDecode(alt.Success?alt.Groups["title"].Value:Regex.Replace(body,"<[^>]*>"," ")).Trim();
                if(title.Length==0)title="Workshop "+id;if(title.Length>200)title=title.Substring(0,200);
                result.Maps.Add(new WorkshopMap {Id=id,Title=title,Availability="Steam search result"});
                if(result.Maps.Count>30)throw new IOException("Steam search layout changed; open the search in Steam.");
            }
            // Current Steam page embeds this public query summary. Older pages
            // without it still support paging, but must not invent total counts.
            var summary=Regex.Match(html,@"current_page[^0-9]{1,24}(?<page>[0-9]+)[^a-z]{1,32}total_pages[^0-9]{1,24}(?<pages>[0-9]+)[^a-z]{1,32}total_count[^0-9]{1,24}(?<count>[0-9]+)",RegexOptions.None,TimeSpan.FromSeconds(2));
            if(summary.Success&&Int32.Parse(summary.Groups["page"].Value)==page) {
                result.TotalPages=Int32.Parse(summary.Groups["pages"].Value);result.TotalCount=Int32.Parse(summary.Groups["count"].Value);
            } else {
                result.TotalCount=-1;result.TotalPages=result.Maps.Count==30?page+1:page;
            }
            if(result.Maps.Count==0&&!(summary.Success&&result.TotalCount==0)&&html.IndexOf("No items",StringComparison.OrdinalIgnoreCase)<0&&html.IndexOf("No results",StringComparison.OrdinalIgnoreCase)<0)
                throw new IOException("Steam did not return a recognizable results page. Try again or open this search in Steam.");
            return result;
        }
        internal static async Task<WorkshopSearchPage> Find(string query,int page) {
            using(var timeout=new CancellationTokenSource(TimeSpan.FromSeconds(20)))
            using(var handler=new HttpClientHandler {AllowAutoRedirect=false,AutomaticDecompression=DecompressionMethods.GZip|DecompressionMethods.Deflate})
            using(var client=new HttpClient(handler))
            using(var reply=await client.GetAsync(Url(query,page),HttpCompletionOption.ResponseHeadersRead,timeout.Token)) {
                reply.EnsureSuccessStatusCode();
                using(var stream=await reply.Content.ReadAsStreamAsync())using(var output=new MemoryStream()) {
                    var buffer=new byte[16384];int count;
                    while((count=await stream.ReadAsync(buffer,0,buffer.Length,timeout.Token))>0){if(output.Length+count>4000000)throw new IOException("Steam’s search page is too large.");output.Write(buffer,0,count);}
                    return Parse(Encoding.UTF8.GetString(output.ToArray()),page);
                }
            }
        }
        internal static void Test() {
            var html="<a href=\"https://steamcommunity.com/sharedfiles/filedetails/?id=1773275497\"><img alt=\"Town &amp; Friends\"></a><a href=\"https://steamcommunity.com/sharedfiles/filedetails/?id=1773275497\">duplicate</a>\"current_page\":1,\"total_pages\":4,\"total_count\":103";
            var page=Parse(html,1);if(page.Maps.Count!=1||page.Maps[0].Title!="Town & Friends"||page.TotalCount!=103||page.TotalPages!=4)throw new Exception("Steam search parsing or duplicate handling failed.");
            if(!Url("town & kitchen",2).Contains("searchtext=town%20%26%20kitchen")||!Url("",1).Contains("appid=555160"))throw new Exception("Workshop searches must scope and encode the query.");
            bool blocked=false;try{Parse("<html>Sign in or retry later</html>",1);}catch(IOException){blocked=true;}if(!blocked)throw new Exception("Steam error pages must not become empty search results.");
            if(Parse("\"current_page\":1,\"total_pages\":0,\"total_count\":0",1).Maps.Count!=0)throw new Exception("Empty search failed.");
        }
    }
}

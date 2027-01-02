#include "owner.h"
#include "folder.h"
#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QLocale>
#include <QRegularExpression>
#include <QSaveFile>
#include <QStandardPaths>
#include <QTemporaryFile>
#include <QUrl>
#include <algorithm>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

namespace {
constexpr qint64 mostPolicy=256*1024,mostRecord=64*1024;
constexpr auto ownerOnly=QFileDevice::ReadOwner|QFileDevice::WriteOwner;
const QStringList units{"goreecloud-commander-mesh","goreecloud-commander-ask","goreecloud-commander-decide","goreecloud-merge-ask","goreecloud-merge-decide","goreecloud-run-ask","goreecloud-run-decide"};

// A file of this account that nobody else can change. Links are refused, like Commander's own programs do.
bool readOwn(const QString &path,qint64 most,QByteArray *out){
 const int fd=::open(QFile::encodeName(path).constData(),O_RDONLY|O_NOFOLLOW|O_NONBLOCK|O_CLOEXEC);
 if(fd<0)return false;
 struct stat s{};
 QFile file;
 if(fstat(fd,&s)!=0||!S_ISREG(s.st_mode)||s.st_uid!=geteuid()||(s.st_mode&022)!=0||s.st_size>most||!file.open(fd,QIODevice::ReadOnly,QFileDevice::AutoCloseHandle)){
  if(!file.isOpen())::close(fd);
  return false;
 }
 *out=file.read(most+1);
 return out->size()<=most;
}
QJsonObject object(const QByteArray &text){return QJsonDocument::fromJson(text).object();}

struct Span{qsizetype from=-1,to=-1;bool found() const{return from>=0;}};
qsizetype blank(const QByteArray &t,qsizetype i){while(i<t.size()&&QByteArray(" \t\r\n").contains(t[i]))++i;return i;}
// The end of one value. The text has been parsed before, so it is known to be valid.
qsizetype past(const QByteArray &t,qsizetype i){
 int depth=0;bool quoted=false;
 for(;i<t.size();++i){
  const char c=t[i];
  if(quoted){if(c=='\\')++i;else if(c=='"'){quoted=false;if(!depth)return i+1;}continue;}
  if(c=='"')quoted=true;
  else if(c=='{'||c=='[')++depth;
  else if(c=='}'||c==']'){if(!depth)return i;if(!--depth)return i+1;}
  else if(!depth&&(c==','||QByteArray(" \t\r\n").contains(c)))return i;
 }
 return i;
}
Span member(const QByteArray &t,const QByteArray &name){
 qsizetype i=blank(t,0);
 if(i>=t.size()||t[i]!='{')return {};
 i=blank(t,i+1);
 while(i<t.size()&&t[i]=='"'){
  const auto end=past(t,i);const auto key=t.mid(i+1,end-i-2);
  i=blank(t,blank(t,end)+1);
  const auto to=past(t,i);
  if(key==name)return {i,to};
  i=blank(t,to);
  if(i<t.size()&&t[i]==',')i=blank(t,i+1);
 }
 return {};
}
QString tidy(const QString &path){
 const QString home=QDir::homePath()+'/';
 auto parts=(path.startsWith(home)?path.mid(home.size()):path).split('/',Qt::SkipEmptyParts);
 if(parts.size()>3)parts=parts.mid(parts.size()-2);
 return parts.join(" / ");
}
QString program(const QString &path){return path.section('/',-1);}
// Control and direction characters could make a line look like something else.
QString visible(const QString &text){
 QString out;out.reserve(text.size());
 for(const QChar c:text){
  if(c.category()==QChar::Other_Control||c.category()==QChar::Other_Format||c==QChar(0x2028)||c==QChar(0x2029))out+="\\u"+QString::number(c.unicode(),16).rightJustified(4,'0');
  else out+=c;
 }
 return out;
}
QString command(const QJsonArray &words){
 QStringList out;
 for(const auto &w:words){const QString s=w.toString();out<<(out.isEmpty()?program(s):(s.isEmpty()||s.contains(QRegularExpression("[\\s\"']"))?'"'+s+'"':s));}
 return visible(out.join(' '));
}
QString span(qint64 seconds){
 if(seconds<60)return seconds==1?"1 second":QString("%1 seconds").arg(seconds);
 const qint64 minutes=(seconds+30)/60;
 return minutes==1?"1 minute":QString("%1 minutes").arg(minutes);
}
QDateTime utc(const QString &text){return QDateTime::fromString(text,Qt::ISODate).toUTC();}
}

Owner::Places Owner::usual(){return {QDir::homePath()+"/.config/gc-commander",QDir::homePath()+"/.local/state/gc-commander"};}

const QList<Owner::Source> &Owner::sources(){
 static const QList<Source> all{
  {"run-policy.json","mesh","receipts-run-ask.jsonl","receipts-run-decide.jsonl",Kind::Commands},
  {"change-policy.json","mesh","receipts-ask.jsonl","receipts-decide.jsonl",Kind::Files},
  {"merge-policy.json","mesh","receipts-merge-ask.jsonl","receipts-merge-decide.jsonl",Kind::Merges},
  {"mesh-policy.json","mesh","receipts.jsonl",{},Kind::Files},
  {"policy.json","local","receipts.jsonl",{},Kind::Files}};
 return all;
}

Owner::Owner(Places places,QObject *parent):QObject(parent),m_places(std::move(places)){
 authorize=[this](std::function<void(bool)> done){
  auto *ask=new QProcess(this);
  connect(ask,&QProcess::errorOccurred,this,[ask,done](QProcess::ProcessError e){if(e==QProcess::FailedToStart){done(false);ask->deleteLater();}});
  connect(ask,&QProcess::finished,this,[ask,done](int code,QProcess::ExitStatus how){done(how==QProcess::NormalExit&&code==0);ask->deleteLater();});
  // Nothing runs with more rights here. The system's own prompt only proves who is sitting at the computer.
  ask->start("/usr/bin/pkexec",{"/usr/bin/true"});
 };
 accepted=[](const QString &file,const QString &path){
  // The program that will read the list has the last word on whether it is a good one.
  QString reader=QDir::homePath()+"/.local/bin/gc-commander";
  if(file=="run-policy.json"){
   const QDir programs(QDir::homePath()+"/.local/share/gc-commander");
   reader.clear();
   for(const auto &d:programs.entryList({"run-*"},QDir::Dirs|QDir::NoSymLinks,QDir::Time))if(QFileInfo(programs.filePath(d+"/gc-run")).isExecutable()){reader=programs.filePath(d+"/gc-run");break;}
  }
  if(reader.isEmpty()||!QFileInfo(reader).isExecutable())return false;
  QProcess check;check.start(reader,{"check-policy",path});
  return check.waitForFinished(5000)&&check.exitStatus()==QProcess::NormalExit&&check.exitCode()==0;
 };
 programsHere=[]{return QFileInfo(QDir::homePath()+"/.local/bin/gc-commander").isExecutable();};
 connect(&m_timer,&QTimer::timeout,this,[this]{refresh();if(++m_turn%3==0)askLink();});
}
void Owner::watch(){askLink();m_timer.start(2000);}
void Owner::say(const QString &text){if(m_notice!=text){m_notice=text;emit noticeChanged();}}
void Owner::setBusy(bool busy){if(m_busy!=busy){m_busy=busy;emit busyChanged();}}
void Owner::setLink(const QString &link){if(m_link!=link){m_link=link;emit linkChanged();}}

QString Owner::when(const QString &text,bool withDay) const{
 const auto at=utc(text).toLocalTime();
 if(!at.isValid())return {};
 const QLocale en(QLocale::English,QLocale::UnitedStates);
 const QString time=en.toString(at.time(),"h:mm AP");
 if(!withDay)return time;
 return (at.date()==now().toLocalTime().date()?QString("Today"):en.toString(at.date(),"MMMM d"))+", "+time;
}

void Owner::refresh(){
 const auto before=std::tuple(m_device,m_client,m_trouble,m_stopped,m_partly,m_permissions,m_running,m_ended);
 const auto seen=std::tuple(m_receipts.size(),m_receiptState,m_receiptTrouble);
 const auto list=m_receipts;
 readRecords();
 readReceipts();
 readPolicies();
 if(before!=std::tuple(m_device,m_client,m_trouble,m_stopped,m_partly,m_permissions,m_running,m_ended))emit changed();
 if(seen!=std::tuple(m_receipts.size(),m_receiptState,m_receiptTrouble)||list!=m_receipts)emit receiptsChanged();
}

void Owner::readPolicies(){
 m_permissions.clear();m_trouble.clear();
 const QLocale en(QLocale::English,QLocale::UnitedStates);
 int found=0,off=0;
 QHash<QString,QPair<int,int>> decided;
 for(const auto &r:std::as_const(m_records)){
  const QString state=r["state"].toString();auto &n=decided[r["grant"].toString()];
  if(state=="discarded")++n.second;else if(state!="waiting"&&state!="withdrawn")++n.first;
 }
 QStringList order{"phone","here","once","self","ended"};
 QHash<QString,QVariantList> groups;
 for(const auto &s:sources()){
  const QString path=m_places.config+'/'+s.file;
  if(!QFileInfo::exists(path)&&!QFileInfo(path).isSymLink())continue;
  QByteArray text;
  const QJsonObject policy=readOwn(path,mostPolicy,&text)?object(text):QJsonObject();
  if(policy["schema"].toInt()!=1){m_trouble=s.file;continue;}
  ++found;
  if(policy["disabled"].toBool())++off;
  if(m_device.isEmpty()||s.file=="run-policy.json")m_device=visible(policy["device_label"].toString());
  QStringList phones;
  for(const auto &a:policy["approvers"].toArray())phones<<visible(a.toObject()["name"].toString());
  phones.sort();
  for(const auto &value:policy["grants"].toArray()){
   const QJsonObject g=value.toObject();
   const QString id=g["id"].toString();
   const auto ends=utc(g["expires_at"].toString());
   QString title,place,can,undo,group="self",warn,used,note;
   QStringList details;
   if(s.kind==Kind::Commands){
    const auto known=g["commands"].toArray();
    place=visible(g["place"].toString());group="phone";
    for(const auto &c:known)details<<visible(c.toObject()["title"].toString());
    if(g["anything"].toBool()){
     title="Run any program";can="do anything your account can do on this computer";undo="Commander can’t undo this";note="Asks you twice";
    }else{
     title=known.isEmpty()?QString("Nothing yet"):details.first();
     if(known.size()>1)title+=QString(" and %1 more").arg(known.size()-1);
     can=known.isEmpty()?QString("nothing"):visible(known.first().toObject()["can"].toString());
     undo=known.isEmpty()?QString():visible(known.first().toObject()["undo"].toString());
     details.clear();
    }
    const auto n=decided.value(id);
    used=n.first+n.second?QString("%1 approved, %2 turned down").arg(n.first).arg(n.second):QString("Never");
   }else if(s.kind==Kind::Merges){
    title="Merge into "+visible(g["repository"].toString().section('/',-1));place="GitHub";group="phone";
    can="change what is public in this project";undo="Another merge can take it back. What was public stays public";
    if(!QFileInfo(policy["token_file"].toString()).isFile())warn="Not ready. Your GitHub key is missing";
   }else{
    QStringList caps;for(const auto &c:g["capabilities"].toArray())caps<<c.toString();
    QStringList programs;for(const auto &p:g["programs"].toArray())programs<<visible(program(p.toString()));
    place=visible(tidy(g["root"].toString()));
    if(caps.contains("write")||caps.contains("remove")){
     const bool once=g["changes"].toString()=="apply";
     title=caps.contains("remove")?"Change and remove files":"Change files";
     can=caps.contains("remove")?"read, change, move and remove files there":"read, change and move files there";
     undo="Each change can be undone";note="Can be undone";group=once?"once":phones.isEmpty()?"here":"phone";
    }else if(caps.contains("run")){
     title=programs.size()==1?"Use "+programs.first():QString("Use %1 programs").arg(programs.size());
     can=g.contains("build")?"build in a work area of its own, without a network":"look at the files there. It can’t change them or use a network";
     undo="Nothing in your folder changes";note="In the sandbox, without a network";details=programs;
    }else{title=caps.contains("read")?"Read files":"See file names";can=caps.contains("search")?"read and search the files there":title=="Read files"?"read the files there":"see the names of the files there";undo="Nothing changes";}
   }
   if(s.kind!=Kind::Commands){
    int n=0;
    for(const auto &log:{s.receipts,s.decisions})for(const auto &r:m_logs.value(log).lines)
     if(r["grant"].toString()==id&&(s.receipts!="receipts.jsonl"||(r["client"].toString().contains("mesh")||r["client"].toString()==m_client)==(s.who=="mesh")))++n;
    used=n?QString(n==1?"Once":"%1 times").arg(n):QString("Never");
   }
   if(!ends.isValid()||ends<=now())group="ended";
   const auto local=ends.toLocalTime();
   // What reaches furthest comes first.
   auto &list=groups[group];
   list.insert(note=="Asks you twice"?0:list.size(),QVariantMap{{"key",s.file+'|'+id},{"id",id},{"who",s.who},{"group",group},{"title",title},{"place",place},{"warn",warn},{"note",note},
    {"until",ends.isValid()?(group=="ended"?"ended ":"until ")+en.toString(local.date(),"MMMM d"):QString("ended")},
    {"untilLong",ends.isValid()?en.toString(local.date(),"MMMM d")+", "+en.toString(local.time(),"h:mm AP"):QString("It has no valid end date")},
    {"soon",group!="ended"&&ends<=now().addDays(3)},{"can",can},{"undo",undo},{"phones",group=="phone"?phones:QStringList()},{"used",used},{"details",details},{"receipts",s.receipts}});
  }
 }
 for(const auto &g:order)m_permissions+=groups[g];
 m_stopped=found>0&&off==found;m_partly=off>0&&off<found;
}

void Owner::readRecords(){
 m_records.clear();m_running.clear();m_ended.clear();
 const QDir folder(m_places.state+"/runs");
 static const QRegularExpression name("^r[1-9][0-9]{0,9}\\.json$");
 QStringList files=folder.entryList({"r*.json"},QDir::Files|QDir::NoSymLinks);
 std::sort(files.begin(),files.end(),[](const QString &a,const QString &b){return a.mid(1).section('.',0,0).toLongLong()>b.mid(1).section('.',0,0).toLongLong();});
 for(const auto &f:std::as_const(files)){
  QByteArray text;
  if(!name.match(f).hasMatch()||!readOwn(folder.filePath(f),mostRecord,&text))continue;
  const QJsonObject r=object(text);
  if(r.isEmpty())continue;
  m_records<<r;
  if(m_client.isEmpty()||m_client=="Apps")m_client=visible(r["client"].toString());
  const QString state=r["state"].toString();
  const auto started=utc(r["started"].toString()),ended=utc(r["ended"].toString());
  QVariantMap row{{"name",f.section('.',0,0)},{"command",command(r["command"].toArray())},{"title",r["title"].toString()=="Run a program"?QString():visible(r["title"].toString())},{"state",state},{"place",visible(r["place"].toString())},
   {"reason",visible(r["reason"].toString())},{"who",visible(r["client"].toString())},{"by",visible(r["decided"].toString())},{"grant",r["grant"].toString()}};
  if(state=="starting"||state=="running"){
   const auto from=started.isValid()?started:now();const qint64 most=r["seconds"].toInteger(),ran=std::clamp<qint64>(from.secsTo(now()),0,most);
   row["approved"]=when(r["decided_at"].toString());row["stops"]=when(from.addSecs(most).toString(Qt::ISODate));
   row["part"]=most>0?double(ran)/double(most):0.;row["ran"]=ran<5?QString("It has just started."):"Running for "+span(ran)+'.';
   row["stopping"]=QFileInfo::exists(folder.filePath(f.section('.',0,0)+".stop"));
   m_running<<row;continue;
  }
  if(state=="waiting")continue;
  const qint64 took=started.isValid()&&ended.isValid()?started.secsTo(ended):0;
  QString result,mark="no";
  if(state=="finished"){const int code=r["exit_code"].toInt(-1);result=code==0?"Worked, "+span(took):QString("Ended with code %1").arg(code);mark=code==0?"ok":"no";}
  else if(state=="discarded"){result="Turned down, did not run";mark="hand";}
  else if(state=="withdrawn"){result="Taken back, did not run";mark="hand";}
  else if(state=="stopped"){result="Stopped after "+span(took);mark="hand";}
  else if(state=="time_limit"){result="Stopped at its time limit";mark="hand";}
  else if(state=="access_ended"){result="Stopped, its permission ended";mark="hand";}
  else result="Nobody knows how it ended";
  const QString at=r["decided_at"].toString().isEmpty()?r["asked"].toString():r["decided_at"].toString();
  row["at"]=at;row["when"]=when(at,true);row["result"]=result;row["mark"]=mark;
  m_ended<<row;
 }
 if(m_client.isEmpty())m_client="Apps";
}

// Every line carries the hash of the line before it. Only what is new gets checked, from where the last look ended.
bool Owner::follow(const QString &file,Log *log,QString *why){
 const QString path=m_places.state+'/'+file;
 const int fd=::open(QFile::encodeName(path).constData(),O_RDONLY|O_NOFOLLOW|O_NONBLOCK|O_CLOEXEC);
 if(fd<0){if(log->read){*why="A log has disappeared";return false;}return true;}
 struct stat s{};QFile f;
 if(fstat(fd,&s)!=0||!S_ISREG(s.st_mode)||s.st_uid!=geteuid()||(s.st_mode&077)!=0||!f.open(fd,QIODevice::ReadOnly,QFileDevice::AutoCloseHandle)){
  if(!f.isOpen())::close(fd);
  *why="A log can’t be trusted, because others could change it";return false;
 }
 if(s.st_size<log->read){*why="A log became shorter";return false;}
 if(s.st_size==log->read)return true;
 if(!f.seek(log->read)){*why="A log can’t be read";return false;}
 static const QByteArray tail=",\"hash\":\"";
 while(!f.atEnd()){
  const QByteArray line=f.readLine(16*1024);
  // Commander may be writing the last line right now. It is read next time.
  if(!line.endsWith('\n')){if(line.size()>=16*1024-1){*why="A line is too long";return false;}break;}
  const QByteArray bare=line.chopped(1);
  const auto cut=bare.size()-64-2-tail.size();
  if(cut<0||bare.mid(cut,tail.size())!=tail||!bare.endsWith("\"}")){*why="A line is damaged";return false;}
  const QByteArray hash=bare.mid(cut+tail.size(),64);
  const QJsonObject r=object(bare);
  if(QCryptographicHash::hash(bare.left(cut+tail.size())+"\"}",QCryptographicHash::Sha256).toHex()!=hash){*why="A line was changed";return false;}
  if(r["previous"].toString().toLatin1()!=log->last||quint64(r["seq"].toInteger())!=log->seq+1){*why="A line is missing";return false;}
  log->last=hash;++log->seq;log->read+=line.size();
  static const QStringList quiet{"list_proposals","read_outcome","read_proposal","list_requests","list_changes","list_merges","list_results","commander_access","command_access","merge_access","read_output","read_command_output","device_status","pull_request_status","change_ended"};
  if(!quiet.contains(r["tool"].toString())||(r["outcome"].toString()=="denied"))log->lines<<r;
 }
 return true;
}

void Owner::readReceipts(){
 bool any=false;
 QStringList files;
 for(const auto &s:sources())for(const auto &f:{s.receipts,s.decisions})if(!f.isEmpty()&&!files.contains(f))files<<f;
 // Once a log is broken, it stays broken while the app is open. The others are still followed.
 for(const auto &f:std::as_const(files)){
  QString why;
  if(!follow(f,&m_logs[f],&why)&&m_receiptState!="broken"){m_receiptState="broken";m_receiptTrouble=why+" ("+f+", after line "+QString::number(m_logs[f].seq)+").";}
  any=any||m_logs[f].seq>0;
 }
 if(m_receiptState!="broken")m_receiptState=any?"intact":"none";
 // Most looks find nothing new.
 qint64 read=0;for(const auto &l:std::as_const(m_logs))read+=l.read;
 const auto day=now().toLocalTime().date();
 if(read==m_describedRead&&m_records==m_describedRecords&&day==m_describedDay)return;
 m_describedRead=read;m_describedRecords=m_records;m_describedDay=day;
 describe();
}

void Owner::describe(){
 QVariantList out;
 const auto add=[&](const QString &at,const QString &what,bool mono,const QString &how,const QString &mark,const QString &result,bool changes,const QString &grant){
  const auto local=utc(at).toLocalTime();
  const QString day=local.date()==now().toLocalTime().date()?QString("Today"):QLocale(QLocale::English,QLocale::UnitedStates).toString(local.date(),local.date().year()==now().toLocalTime().date().year()||now().toLocalTime().date().addMonths(-6)<local.date()?"MMMM d":"MMMM d, yyyy");
  out<<QVariantMap{{"at",at},{"day",day},{"time",when(at)},{"what",what},{"mono",mono},{"how",how},{"mark",mark},{"result",result},{"changes",changes},{"refused",result=="Refused"},{"grant",grant}};
 };
 for(const auto &r:std::as_const(m_ended)){
  const auto m=r.toMap();const QString s=m["state"].toString(),by=m["by"].toString();
  add(m["at"].toString(),m["title"].toString().isEmpty()?m["command"].toString():m["title"].toString(),m["title"].toString().isEmpty(),s=="discarded"?"Turned down on "+by:s=="withdrawn"?"Taken back by "+m["who"].toString():by.isEmpty()?QString("Not decided"):"Approved on "+by,m["mark"].toString(),s=="discarded"||s=="withdrawn"?QString("Did not run"):m["result"].toString(),s!="discarded"&&s!="withdrawn",m["grant"].toString());
 }
 for(const auto &r:std::as_const(m_records))if(r["state"].toString()=="running"||r["state"].toString()=="starting")
  add(r["decided_at"].toString(),command(r["command"].toArray()),true,"Approved on "+visible(r["decided"].toString()),"run","Running",true,r["grant"].toString());
 static const QHash<QString,QString> names{{"read_file","Read"},{"list_directory","Look into"},{"search_files","Search in"},{"file_details","Look at"},{"write_file","Write"},{"edit_file","Edit"},{"create_folder","Create the folder"},{"move_item","Move"},{"remove_item","Remove"},{"undo_change","Undo change"},{"save_result","Save the result"},{"request_merge","Merge"},{"clear_work_area","Clear the work area"},{"stop_command","Stop a command"},{"request_command","Run"},{"start_command","Run"}};
 static const QStringList makes{"write_file","edit_file","create_folder","move_item","remove_item","undo_change","save_result"};
 static const QRegularExpression signedBy("^(.*) \\(([a-z][0-9]+)\\): (apply|discard), signed by ([a-z0-9-]{1,32})");
 for(auto it=m_logs.cbegin();it!=m_logs.cend();++it){
  QHash<QString,QList<qsizetype>> open;
  for(const auto &r:it->lines){
   const QString tool=r["tool"].toString(),outcome=r["outcome"].toString(),grant=r["grant"].toString(),at=r["time"].toString();
   const QString target=visible(r["target"].toString());
   const bool refused=outcome=="denied"||outcome=="invalid_request";
   if(tool=="command_ended"){
    auto &waiting=open[grant];
    if(!waiting.isEmpty()){
     const auto i=waiting.takeFirst();auto m=out[i].toMap();const bool good=outcome=="exit_0";
     m["mark"]=good?"ok":"no";m["result"]=good?QString("Worked"):outcome.startsWith("exit_")?"Ended with code "+outcome.mid(5):QString("Stopped");
     out[i]=m;
    }
    continue;
   }
   if(tool=="decide_proposal"){
    const auto m=signedBy.match(target);
    if(m.hasMatch()&&m.captured(2).startsWith('r')&&outcome=="ok")continue;
    const bool yes=m.captured(3)=="apply";
    if(m.hasMatch())add(at,(m.captured(2).startsWith('m')?"Merge ":"Change ")+m.captured(1),false,(yes?"Approved on ":"Turned down on ")+m.captured(4),refused?"no":yes?(outcome=="ok"||outcome=="applied"?"ok":"no"):"hand",refused?"Refused":!yes?"Did not happen":outcome=="ok"||outcome=="applied"?"Done":"Not done",yes&&!refused,grant);
    else if(refused)add(at,"A decision that did not count",false,"Not signed as it should be","no","Refused",false,grant);
    continue;
   }
   if((tool=="request_command"||tool=="withdraw_command")&&!refused)continue;
   if(tool=="start_command"){
    const QString line=target.section(": ",1);const QString words=line.isEmpty()?target:program(line.section(' ',0,0))+(line.contains(' ')?' '+line.section(' ',1):QString());
    add(at,words,true,refused?"Not on your list":"By itself, in the sandbox",refused?"no":"run",refused?"Refused":"Started",false,grant);
    if(!refused)open[grant]<<out.size()-1;
    continue;
   }
   const QString what=(names.contains(tool)?names[tool]:QString(tool).replace('_',' '))+(target=="-"||target.isEmpty()?QString():' '+target);
   const bool made=outcome=="applied"||outcome=="undone";
   add(at,what,false,refused?"Not on your list":makes.contains(tool)?(made?"At once, can be undone":"Asked"):"By itself",refused||outcome=="unavailable"||outcome=="changed_meanwhile"?"no":outcome=="discarded"?"hand":"ok",
    refused?"Refused":outcome=="undone"?"Undone":outcome=="discarded"?"Turned down":outcome=="changed_meanwhile"?"Not done, it had changed":outcome=="unavailable"?"Did not work":"Worked",made,grant);
  }
 }
 std::stable_sort(out.begin(),out.end(),[](const QVariant &a,const QVariant &b){return a.toMap()["at"].toString()>b.toMap()["at"].toString();});
 m_receipts=out;
}

bool Owner::takeOut(const QByteArray &text,const QString &id,QByteArray *result){
 QJsonObject wanted=object(text);
 QJsonArray grants=wanted["grants"].toArray();
 qsizetype at=-1;
 for(qsizetype i=0;i<grants.size();++i)if(grants[i].toObject()["id"].toString()==id){if(at>=0)return false;at=i;}
 if(at<0)return false;
 const Span list=member(text,"grants");
 if(!list.found()||text[list.from]!='[')return false;
 QList<Span> items;
 for(auto i=blank(text,list.from+1);i<list.to&&text[i]!=']';){const auto to=past(text,i);items<<Span{i,to};i=blank(text,to);if(text[i]==',')i=blank(text,i+1);}
 if(items.size()!=grants.size())return false;
 QByteArray out=text;
 if(items.size()==1)out.replace(list.from,list.to-list.from,"[]");
 else if(at+1<items.size())out.remove(items[at].from,items[at+1].from-items[at].from);
 else out.remove(items[at-1].to,items[at].to-items[at-1].to);
 grants.removeAt(at);wanted["grants"]=grants;
 // Whatever the text looks like now, it must mean exactly the old policy without this one grant.
 if(object(out)!=wanted)return false;
 *result=out;return true;
}
bool Owner::putIn(const QByteArray &text,const QByteArray &grant,QByteArray *result){
 QJsonObject wanted=object(text);const QJsonObject one=object(grant);
 QJsonArray grants=wanted["grants"].toArray();
 const QString id=one["id"].toString();
 if(id.isEmpty())return false;
 for(const auto &g:std::as_const(grants))if(g.toObject()["id"].toString()==id)return false;
 const Span list=member(text,"grants");
 if(!list.found()||text[list.from]!='[')return false;
 qsizetype last=-1;
 for(auto i=blank(text,list.from+1);i<list.to&&text[i]!=']';){last=past(text,i);i=blank(text,last);if(text[i]==',')i=blank(text,i+1);}
 QByteArray out=text;
 if(last<0)out.replace(list.from,list.to-list.from,"[\n    "+grant+"\n  ]");
 else out.insert(last,",\n    "+grant);
 grants<<one;wanted["grants"]=grants;
 // Exactly the old list and this one permission, and nothing else.
 if(object(out)!=wanted)return false;
 *result=out;return true;
}
bool Owner::setDisabled(const QByteArray &text,bool disabled,QByteArray *result){
 QJsonObject wanted=object(text);
 if(wanted.isEmpty())return false;
 if(wanted["disabled"].toBool()==disabled){*result=text;return true;}
 const Span at=member(text,"disabled");
 QByteArray out=text;
 if(at.found())out.replace(at.from,at.to-at.from,disabled?"true":"false");
 else out.insert(blank(text,0)+1,"\n  \"disabled\": true,");
 wanted["disabled"]=disabled;
 if(object(out)!=wanted)return false;
 *result=out;return true;
}

bool Owner::change(const QString &file,const std::function<bool(const QByteArray&,QByteArray*)> &edit){
 const QString path=m_places.config+'/'+file;
 QByteArray before,after,again;
 if(!readOwn(path,mostPolicy,&before)||!edit(before,&after))return false;
 if(after==before)return true;
 const QString kept=path+".before-app";
 QSaveFile copy(kept);
 if(!copy.open(QIODevice::WriteOnly)||!copy.setPermissions(ownerOnly)||copy.write(before)!=before.size()||!copy.commit())return false;
 QSaveFile out(path);
 if(!out.open(QIODevice::WriteOnly)||!out.setPermissions(ownerOnly)||out.write(after)!=after.size())return false;
 // Somebody else may have saved it in the meantime. Their change must not get lost.
 if(!readOwn(path,mostPolicy,&again)||again!=before){out.cancelWriting();return false;}
 if(!out.commit())return false;
 return readOwn(path,mostPolicy,&again)&&again==after;
}

bool Owner::endPermission(const QString &key){
 const QString file=key.section('|',0,0),id=key.section('|',1);
 const bool known=std::any_of(sources().begin(),sources().end(),[&](const Source &s){return s.file==file;});
 const bool done=known&&change(file,[&](const QByteArray &t,QByteArray *o){return takeOut(t,id,o);});
 say(done?QString():QString("That permission did not end. Its list changed meanwhile, or it can’t be written. Try again, or stop everything."));
 refresh();return done;
}
bool Owner::stopCommand(const QString &name){
 static const QRegularExpression good("^r[1-9][0-9]{0,9}$");
 bool done=false;
 if(good.match(name).hasMatch()&&std::any_of(m_running.begin(),m_running.end(),[&](const QVariant &r){return r.toMap()["name"]==name;})){
  const int fd=::open(QFile::encodeName(m_places.state+"/runs/"+name+".stop").constData(),O_WRONLY|O_CREAT|O_NOFOLLOW|O_CLOEXEC,0600);
  done=fd>=0;if(fd>=0)::close(fd);
 }
 say(done?QString():QString("The command could not be stopped from here. Stop everything instead."));
 refresh();return done;
}
bool Owner::stopEverything(){
 QStringList left;
 for(const auto &s:sources()){
  const QString path=m_places.config+'/'+s.file;
  if(!QFileInfo::exists(path)&&!QFileInfo(path).isSymLink())continue;
  const auto off=[](const QByteArray &t,QByteArray *o){return setDisabled(t,true,o);};
  // One more try: a change by somebody else a moment ago is no reason to leave access on.
  if(!change(s.file,off)&&!change(s.file,off))left<<s.file;
 }
 say(left.isEmpty()?QString():"Not everything stopped. Access through "+left.join(" and ")+" may still be on.");
 refresh();return left.isEmpty();
}
void Owner::turnOnAgain(){
 if(m_busy)return;
 setBusy(true);
 authorize([this](bool yes){
  setBusy(false);
  if(!yes){say("Access stays off, because your password was not confirmed.");return;}
  QStringList left;
  for(const auto &s:sources()){
   if(!QFileInfo::exists(m_places.config+'/'+s.file))continue;
   if(!change(s.file,[](const QByteArray &t,QByteArray *o){return setDisabled(t,false,o);}))left<<s.file;
  }
  say(left.isEmpty()?QString():"Access through "+left.join(" and ")+" could not be turned on.");
  refresh();
 });
}

namespace {
QString listFor(const QString &what){return what=="read"?"mesh-policy.json":what=="change"||what=="look"?"change-policy.json":what=="run"?"run-policy.json":QString();}
// How Commander's programs and phones name the place.
QString placeOf(const QString &path){const QString home=QDir::homePath()+'/';return visible((path.startsWith(home)?path.mid(home.size()):path.mid(1)).split('/',Qt::SkipEmptyParts).join(" / "));}
QByteArray quoted(const QString &text){const auto a=QJsonDocument(QJsonArray{text}).toJson(QJsonDocument::Compact);return a.mid(1,a.size()-2);}
}
QStringList Owner::lookPrograms() const{
 static const QStringList all{"git","rg","grep","find","ls","cat","head","tail","wc","sort","uniq","cut","diff","jq","sed","tree","stat","file","du","sha256sum","shellcheck","python3"};
 QStringList here;for(const auto &p:all)if(QFileInfo("/usr/bin/"+p).isExecutable())here<<p;
 return here;
}
QVariantMap Owner::setup() const{
 QSet<QString> phones;QString merge="none";
 for(const auto &s:sources()){
  QByteArray t;if(!readOwn(m_places.config+'/'+s.file,mostPolicy,&t))continue;
  const auto p=object(t);
  for(const auto &a:p["approvers"].toArray())phones<<visible(a.toObject()["name"].toString());
  if(s.kind==Kind::Merges&&!p["grants"].toArray().isEmpty())merge=QFileInfo(p["token_file"].toString()).isFile()?"ready":"missing";
 }
 QStringList names=phones.values();names.sort();
 return {{"programs",programsHere()},{"phones",names},{"link",m_link},{"merge",merge},{"mergeTool",!QStandardPaths::findExecutable("gc-merge-key",{QDir::homePath()+"/.local/bin"}).isEmpty()}};
}
QVariantMap Owner::canGive(const QString &what) const{
 const auto no=[](const QString &why){return QVariantMap{{"good",false},{"why",why},{"phones",QStringList()}};};
 const QString file=listFor(what),path=m_places.config+'/'+file;
 if(file.isEmpty())return no("That can’t be given.");
 if(!QFileInfo::exists(path)&&!QFileInfo(path).isSymLink())return no("This computer is not set up for that yet.");
 QByteArray text;
 const QJsonObject policy=readOwn(path,mostPolicy,&text)?object(text):QJsonObject();
 if(policy["schema"].toInt()!=1)return no("Commander can’t trust "+file+", so nothing can be added to it.");
 if(policy["disabled"].toBool())return no("Access is stopped. Turn it on again first.");
 if(policy["grants"].toArray().size()>=64)return no("The list is full. End a permission first.");
 QStringList phones;for(const auto &a:policy["approvers"].toArray())phones<<visible(a.toObject()["name"].toString());
 phones.sort();
 if(what=="run"&&phones.isEmpty())return no("No phone can decide about commands yet.");
 return {{"good",true},{"why",QString()},{"phones",phones}};
}
QVariantMap Owner::lookInto(const QUrl &url) const{
 const Folder f=lookAtFolder(url.toLocalFile(),{m_places.config,m_places.state,QDir::homePath()+"/.local/share/gc-commander"});
 QString text=f.why;
 if(f.good){
  text=f.more?QString("More than %1 files.").arg(QLocale(QLocale::English).toString(f.files)):f.files==1?QString("One file."):QLocale(QLocale::English).toString(f.files)+" files.";
  if(f.hidden)text+=f.hidden==1?QString(" Commander hides one more, because it looks like a secret."):QString(" Commander hides %1 more, because they look like secrets.").arg(f.hidden);
 }
 const QString place=f.good?placeOf(f.path):QString();
 return {{"good",f.good},{"text",text},{"place",place},{"name",place.section(" / ",-1)},{"hidden",f.hidden},{"url",f.good?QUrl::fromLocalFile(f.path):QUrl()}};
}
QString Owner::endOf(int days,bool withTime) const{
 const auto at=now().addDays(days).toLocalTime();const QLocale en(QLocale::English,QLocale::UnitedStates);
 return en.toString(at.date(),"MMMM d")+(withTime?", "+en.toString(at.time(),"h:mm AP"):QString());
}
QString Owner::freeId(const QString &path) const{
 QString name=path.section('/',-1).toLower().normalized(QString::NormalizationForm_D);
 name.replace(QRegularExpression("[^a-z0-9]+"),"-");name=name.left(26);
 while(name.startsWith('-'))name.remove(0,1);
 while(name.endsWith('-'))name.chop(1);
 if(name.isEmpty())name="folder";
 // Receipts know a permission by this name, so an earlier one never comes back with another meaning.
 QSet<QString> used;
 for(const auto &s:sources()){QByteArray t;if(readOwn(m_places.config+'/'+s.file,mostPolicy,&t))for(const auto &g:object(t)["grants"].toArray())used<<g.toObject()["id"].toString();}
 for(const auto &l:std::as_const(m_logs))for(const auto &r:l.lines)used<<r["grant"].toString();
 for(const auto &r:std::as_const(m_records))used<<r["grant"].toString();
 QString id=name;for(int n=2;used.contains(id);++n)id=name+'-'+QString::number(n);
 return id;
}
QByteArray Owner::draft(const QString &what,const QString &path,const QString &who,int days,const QString &id) const{
 if(!QList<int>{1,7,30,90}.contains(days))return {};
 const QByteArray ends="\"expires_at\": "+quoted(now().addDays(days).toUTC().toString("yyyy-MM-dd'T'HH:mm:ss'Z'"))+"}";
 const QByteArray start="{\"id\": "+quoted(id)+", ";
 if(what=="run"){
  const QString place=placeOf(path);
  // The phone shows this line, so it has to fit.
  return start+"\"folder\": "+quoted(path)+", \"place\": "+quoted(place.size()>64?"… / "+place.section(" / ",-1).right(58):place)+", \"anything\": true, "+ends;
 }
 const QByteArray root=start+"\"root\": "+quoted(path)+", \"capabilities\": ";
 if(what=="read")return root+"[\"list\", \"read\", \"search\"], "+ends;
 if(what=="look"){
  QByteArray programs;for(const auto &p:lookPrograms())programs+=(programs.isEmpty()?"":", ")+quoted("/usr/bin/"+p);
  return programs.isEmpty()?QByteArray():root+"[\"list\", \"read\", \"search\", \"run\"], \"programs\": ["+programs+"], "+ends;
 }
 if(what=="change"&&who=="phone")return root+"[\"list\", \"read\", \"search\", \"write\"], "+ends;
 if(what=="change"&&who=="nobody")return root+"[\"list\", \"read\", \"search\", \"write\"], \"changes\": \"apply\", "+ends;
 return {};
}
void Owner::give(const QString &what,const QUrl &url,const QString &who,int days){
 if(m_busy)return;
 const QString file=listFor(what);
 const auto check=[this,what,url,who](QString *path){
  const auto can=canGive(what);
  if(!can["good"].toBool())return can["why"].toString();
  // Without a phone, each change would wait for somebody who cannot answer.
  if(what=="change"&&who=="phone"&&can["phones"].toStringList().isEmpty())return QString("No phone can decide about changes yet.");
  const auto folder=lookInto(url);
  if(!folder["good"].toBool())return folder["text"].toString();
  *path=folder["url"].toUrl().toLocalFile();return QString();
 };
 QString path;
 const QString why=check(&path);
 if(!why.isEmpty()){say(why);return;}
 if(draft(what,path,who,days,"a").isEmpty()){say("That can’t be given.");return;}
 setBusy(true);
 authorize([this,what,who,days,file,path,check](bool yes){
  setBusy(false);
  if(!yes){say("Nothing was allowed, because your password was not confirmed.");return;}
  // Time has passed. Everything is looked at once more, and the folder must still be the same one.
  QString again;
  const QString changed=check(&again);
  if(!changed.isEmpty()||again!=path){say("Nothing was allowed, because the folder or the list changed meanwhile. Try again.");return;}
  const QString id=freeId(path);
  const QByteArray grant=draft(what,path,who,days,id);
  const bool done=change(file,[&](const QByteArray &t,QByteArray *o){
   if(!putIn(t,grant,o)||o->size()>mostPolicy)return false;
   QTemporaryFile trial(m_places.config+"/.trial-XXXXXX.json");
   return trial.open()&&trial.setPermissions(ownerOnly)&&trial.write(*o)==o->size()&&trial.flush()&&accepted(file,trial.fileName());
  });
  say(done?QString():QString("Nothing was allowed. Commander’s own program did not accept the new list, or the list changed meanwhile."));
  refresh();
  if(done)emit given(file+'|'+id);
 });
}

QString Owner::withoutPrivate(const QString &given) const{
 QString text=given;
 const QString home=QDir::homePath();
 text.replace(home,"~");
 const QString account=home.section('/',-1);
 if(account.size()>2)text.replace(QRegularExpression("(?<![A-Za-z0-9])"+QRegularExpression::escape(account)+"(?![A-Za-z0-9])"),"[account]");
 text.replace(QRegularExpression("[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\\.[A-Za-z]{2,}"),"[email address]");
 text.replace(QRegularExpression("(?<![0-9.])(?:[0-9]{1,3}\\.){3}[0-9]{1,3}(?![0-9.])"),"[network address]");
 // Long mixed words are more often a key than a name.
 text.replace(QRegularExpression("(?<![A-Za-z0-9_-])(?=[A-Za-z0-9_-]*[0-9])(?=[A-Za-z0-9_-]*[A-Za-z])[A-Za-z0-9_-]{24,}"),"[hidden]");
 return text;
}
bool Owner::saveReport(const QUrl &folder,const QString &text){
 const QString to=folder.toLocalFile(),name="Commander report "+now().toLocalTime().toString("yyyy-MM-dd HH-mm-ss")+".txt";
 const QByteArray bytes=text.toUtf8();
 QFile out(to+'/'+name);
 const bool good=!to.isEmpty()&&!bytes.isEmpty()&&bytes.size()<=64*1024&&out.open(QIODevice::WriteOnly|QIODevice::NewOnly)&&out.setPermissions(ownerOnly)&&out.write(bytes)==bytes.size()&&out.flush();
 say(good?"Saved as “"+name+"”. Nothing was sent.":QString("The report could not be saved there."));
 return good;
}

void Owner::askLink(){
 auto *ask=new QProcess(this);
 connect(ask,&QProcess::errorOccurred,this,[this,ask](QProcess::ProcessError e){if(e==QProcess::FailedToStart){setLink("none");ask->deleteLater();}});
 connect(ask,&QProcess::finished,this,[this,ask](int,QProcess::ExitStatus){
  int there=0,up=0;
  for(const auto &block:ask->readAllStandardOutput().split('\n')){
   if(block=="LoadState=loaded")++there;
   if(block=="ActiveState=active"||block=="ActiveState=activating")++up;
  }
  setLink(!there?"none":up<there?"down":"up");ask->deleteLater();
 });
 ask->start("/usr/bin/systemctl",QStringList{"--user","show","--property=LoadState,ActiveState"}+units);
}
void Owner::startLink(){
 if(m_busy)return;
 setBusy(true);
 auto *start=new QProcess(this);
 const auto done=[this,start](bool good){setBusy(false);say(good?QString():QString("The link did not start. Its log says why: journalctl --user -u goreecloud-commander-mesh"));askLink();start->deleteLater();};
 connect(start,&QProcess::errorOccurred,this,[done](QProcess::ProcessError e){if(e==QProcess::FailedToStart)done(false);});
 connect(start,&QProcess::finished,this,[done](int code,QProcess::ExitStatus how){done(how==QProcess::NormalExit&&code==0);});
 start->start("/usr/bin/systemctl",QStringList{"--user","start"}+units);
}

bool Owner::saveReceipts(const QUrl &folder){
 const QString to=folder.toLocalFile();
 const QString name=to+"/Commander receipts "+now().toLocalTime().toString("yyyy-MM-dd HH-mm-ss");
 bool good=!to.isEmpty()&&QDir().mkdir(name)&&QFile::setPermissions(name,ownerOnly|QFileDevice::ExeOwner);
 int saved=0;
 for(auto it=m_logs.cbegin();good&&it!=m_logs.cend();++it){
  const QString from=m_places.state+'/'+it.key();
  if(!QFileInfo::exists(from))continue;
  good=QFile::copy(from,name+'/'+it.key())&&QFile::setPermissions(name+'/'+it.key(),ownerOnly);++saved;
 }
 good=good&&saved>0;
 say(good?"Saved "+QString::number(saved)+" logs in “"+QFileInfo(name).fileName()+"”.":QString("The receipts could not be saved there."));
 return good;
}

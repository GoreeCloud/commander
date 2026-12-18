#include "inventory.h"
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonArray>
#include <QJsonObject>
#include <QSet>
#include <QRegularExpression>
namespace {
const QStringList platforms={"Linux","Windows","macOS","Android","iOS","Other"};
const QStringList health={"healthy","degraded","offline","unknown"};
const QRegularExpression timestampPattern(QStringLiteral("^\\d{4}-\\d{2}-\\d{2}T\\d{2}:\\d{2}:\\d{2}\\.\\d{3}Z$"));
const QRegularExpression unsafeName(QStringLiteral("[\\x{0000}-\\x{001f}\\x{007f}-\\x{009f}\\x{202a}-\\x{202e}\\x{2066}-\\x{2069}]"));
}
void Inventory::reject(const QString &reason){noticeText=reason+" Previous records retained.";emit changed();}
bool Inventory::importBytes(const QByteArray &data,const QDateTime &now){
 if(data.size()>65536){reject("File exceeds 64 KiB.");return false;}
 QJsonParseError error; const auto doc=QJsonDocument::fromJson(data,&error);
 if(error.error!=QJsonParseError::NoError||!doc.isArray()||doc.array().size()>100){reject("Expected a JSON array of at most 100 records.");return false;}
 QVariantList next; QSet<QString> seen;
 for(const auto &v:doc.array()){
  auto invalid=[&](){reject("Invalid record "+QString::number(next.size()+1)+".");return false;};
  if(!v.isObject())return invalid();const auto o=v.toObject();
  if(o.size()!=4||!o.value("name").isString()||!o.value("platform").isString()||!o.value("health").isString()||!o.value("observedAt").isString())return invalid();
  const auto name=o.value("name").toString(),platform=o.value("platform").toString(),state=o.value("health").toString(),stamp=o.value("observedAt").toString();
  const auto key=name.toCaseFolded();
  const auto date=QDateTime::fromString(stamp,Qt::ISODateWithMs);
  if(name.isEmpty()||name.size()>80||name.trimmed()!=name||unsafeName.match(name).hasMatch()||seen.contains(key)||!platforms.contains(platform)||!health.contains(state)||!timestampPattern.match(stamp).hasMatch()||!date.isValid()||date.toUTC().toString(Qt::ISODateWithMs)!=stamp||date>now)return invalid();
  seen.insert(key);next.append(QVariantMap{{"name",name},{"platform",platform},{"health",state},{"observedAt",stamp}});
 }
 records=next;sourceText="Manually imported data - not live verified";noticeText=QString("Loaded %1 records.").arg(records.size());emit changed();return true;
}
QString Inventory::effectiveStatus(const QVariantMap &r,const QDateTime &now){
 const auto date=QDateTime::fromString(r.value("observedAt").toString(),Qt::ISODateWithMs);
 if(!date.isValid()||date>now)return "unknown";
 return date.msecsTo(now)>=86400000?"stale":r.value("health").toString();
}
QVariantMap Inventory::counts() const{
 QVariantMap result{{"healthy",0},{"degraded",0},{"offline",0},{"unknown",0},{"stale",0}};
 const auto now=QDateTime::currentDateTimeUtc();
 for(const auto &v:records){
  const auto key=effectiveStatus(v.toMap(),now);
  if(result.contains(key))result[key]=result.value(key).toInt()+1;
 }
 return result;
}
QVariantList Inventory::rows() const{
 QVariantList result;const auto now=QDateTime::currentDateTimeUtc();
 for(const auto &v:records){auto r=v.toMap();const auto effective=effectiveStatus(r,now);
  if(!(r["name"].toString()+" "+r["platform"].toString()).contains(query,Qt::CaseInsensitive)||(statusFilter!="all"&&statusFilter!=effective))continue;
  r["status"]=effective;result.append(r);}
 return result;
}
void Inventory::setFilter(const QString &q,const QString &s){query=q.trimmed().left(80);statusFilter=s;emit changed();}
void Inventory::clear(){records.clear();sourceText="No data loaded";noticeText="Inventory cleared from memory.";emit changed();}
void Inventory::loadDemo(){
 const auto now=QDateTime::currentDateTimeUtc();
 QJsonArray a;const auto add=[&](QString n,QString p,QString s,int age){a.append(QJsonObject{{"name",n},{"platform",p},{"health",s},{"observedAt",now.addSecs(-age).toString(Qt::ISODateWithMs)}});};
 add("Example Linux workstation","Linux","healthy",60);add("Example Android phone","Android","degraded",300);add("Example server","Linux","offline",90000);
 if(importBytes(QJsonDocument(a).toJson(QJsonDocument::Compact),now)){sourceText="Synthetic examples - not live devices";emit changed();}
}
void Inventory::importFile(const QUrl &url){
 if(!url.isLocalFile()||!url.host().isEmpty()){reject("Choose a local JSON file.");return;}
 const auto path=url.toLocalFile();const QFileInfo info(path);
 if(!info.isFile()||info.isSymLink()||info.size()>65536){reject("Choose a regular file up to 64 KiB.");return;}
 QFile f(path);if(!f.open(QIODevice::ReadOnly)){reject("Unable to read the file.");return;}
 const auto bytes=f.read(65537);if(f.error()!=QFileDevice::NoError||!f.atEnd()){reject("Unable to read a bounded file.");return;}
 importBytes(bytes,QDateTime::currentDateTimeUtc());
}
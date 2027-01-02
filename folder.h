#pragma once
#include <QString>
#include <QStringList>
// A folder that the owner wants to share, looked at before anything is allowed.
struct Folder {
 bool good=false;
 QString why,path;
 int files=0,hidden=0;
 bool more=false;
};
// Names that usually hold secrets. The device core hides the same ones, and a test compares the two lists.
bool looksSecret(const QString &name);
struct SecretNames{QStringList names,starts,ends;};
const SecretNames &secretNames();
Folder lookAtFolder(const QString &path,const QStringList &ownFolders);

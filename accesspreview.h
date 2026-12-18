#pragma once
#include <QObject>
#include <QString>
class AccessPreview final : public QObject {
 Q_OBJECT
public:
 using QObject::QObject;
 // Synthetic UX rehearsal only. Never a real authorization decision.
 Q_INVOKABLE QString outcome(int scenario, bool revoked) const;
};

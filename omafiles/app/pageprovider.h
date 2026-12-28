// SPDX-License-Identifier: MIT
#pragma once
#include "imagejobs.h"

// image://page/<id>?n=3   a page of a PDF
class PageProvider : public ImageJobs {
public:
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requested) override;
};

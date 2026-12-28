(function () {
  var invoke = window.__TAURI__.core.invoke;
  var listen = window.__TAURI__.event.listen;

  var title = document.getElementById('title');
  var subtitle = document.getElementById('subtitle');
  var bar = document.getElementById('bar');
  var fill = document.getElementById('fill');
  var numbers = document.getElementById('numbers');
  var size = document.getElementById('size');
  var rate = document.getElementById('rate');
  var question = document.getElementById('question');
  var actions = document.getElementById('actions');

  function megabytes(bytes) {
    return (bytes / 1048576).toFixed(1) + ' MB';
  }

  function versionLabel(version) {
    return version === 'latest' ? 'Latest version' : 'Version ' + version;
  }

  function button(label, style, handler) {
    var element = document.createElement('button');
    element.type = 'button';
    element.textContent = label;
    if (style) element.className = style;
    element.addEventListener('click', handler);
    actions.appendChild(element);
  }

  function reset() {
    document.body.classList.remove('error');
    actions.textContent = '';
    question.hidden = true;
    bar.hidden = false;
    numbers.hidden = false;
  }

  function fail(message) {
    reset();
    document.body.classList.add('error');
    title.textContent = 'Download failed';
    subtitle.textContent = message;
    bar.hidden = true;
    numbers.hidden = true;
    button('Try again', 'primary', begin);
    button('Download page', '', function () {
      invoke('open_releases');
    });
  }

  var screens = {
    checking: function () {
      reset();
      title.textContent = 'Checking for the latest version';
      subtitle.textContent = 'Connecting to GitHub...';
      bar.className = 'bar indeterminate';
      fill.style.width = '';
      size.textContent = '';
      rate.textContent = '';
    },

    downloading: function (data) {
      reset();
      title.textContent = 'ProjectOLDR.exe is downloading';
      subtitle.textContent = versionLabel(data.version);
      if (data.total > 0) {
        var percent = Math.min(100, (data.downloaded / data.total) * 100);
        bar.className = 'bar';
        fill.style.width = percent + '%';
        size.textContent = megabytes(data.downloaded) + ' of ' + megabytes(data.total);
        rate.textContent = Math.floor(percent) + '%' + (data.speed > 0 ? ' \u00b7 ' + megabytes(data.speed) + '/s' : '');
      } else {
        bar.className = 'bar indeterminate';
        fill.style.width = '';
        size.textContent = megabytes(data.downloaded) + ' downloaded';
        rate.textContent = data.speed > 0 ? megabytes(data.speed) + '/s' : '';
      }
    },

    verifying: function () {
      title.textContent = 'Checking the file';
      rate.textContent = '';
    },

    done: function (data) {
      reset();
      title.textContent = 'ProjectOLDR.exe is ready';
      subtitle.textContent = versionLabel(data.version) + ' saved to your Downloads folder.' + (data.verified ? ' Checksum verified.' : '');
      bar.hidden = true;
      numbers.hidden = true;
      question.hidden = false;
      button('Launch now', 'primary', function () {
        invoke('launch').catch(fail);
      });
      button('Not now', '', function () {
        invoke('close_app');
      });
      button('Show in folder', 'link', function () {
        invoke('show_in_folder').catch(fail);
      });
    },

    failed: function (data) {
      fail(data.message);
    }
  };

  function begin() {
    screens.checking();
    invoke('start').catch(function (error) {
      fail(String(error));
    });
  }

  document.getElementById('minimize').addEventListener('click', function () {
    invoke('minimize');
  });
  document.getElementById('close').addEventListener('click', function () {
    invoke('close_app');
  });
  document.addEventListener('contextmenu', function (event) {
    event.preventDefault();
  });

  listen('progress', function (event) {
    var data = event.payload;
    if (screens[data.stage]) screens[data.stage](data);
  }).then(begin);
})();

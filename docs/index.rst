=======
expectb
=======

``expectb`` runs a script that sends bytes to an I/O object, such as a
network socket, and checks the bytes that come back. It is meant for
testing software that speaks a byte-oriented protocol: the script plays
the other end of the conversation, and ``expectb`` exits with a failure
status as soon as the software under test says something unexpected.

Running expectb
===============

::

    expectb [options] [-c commands]... [[-f] cmdfile] io-type[:attributes] [io-args]...

The script is the ``-c`` commands, in the order given, followed by the
contents of ``cmdfile``. ``cmdfile`` is given by ``-f``, ``--from-file``
or the first argument; when ``-c`` or ``-f`` is used, the first argument
is ``io-type`` instead. A ``cmdfile`` of ``-`` means standard input.

The whole script is read and parsed before any of it is run, so a script
with a syntax error does nothing. The ``expectb(1)`` man page, in
``expectb-cmd/doc``, describes the options and I/O objects.

Script syntax
=============

This is made from the parser's grammar by ``make grammar``. Brackets
mark something optional, ``*`` zero or more and ``+`` one or more. In an
``expect-byte``, the second ``hex`` is a mask: only the bits set in it
are compared.

.. include:: grammar.txt
   :literal:
